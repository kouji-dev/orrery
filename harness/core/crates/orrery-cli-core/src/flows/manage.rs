//! The commands that manage a session's surroundings rather than its model:
//! `/new`, `/mcp`, `/skills`, `/profile` and `!command`. `/providers` has a module of its
//! own, `setup`.
//!
//! Same rules as the rest of [`super`]: each runs in the host as a run of its
//! own, asks with surfaces, and writes only the user layer. What each can and
//! cannot do *live* is said in its answer rather than left to be discovered:
//! a skill reaches the next message, and so does an MCP server added or
//! removed (decision 0060 §5: the tool registry is built again).

use std::path::PathBuf;
use std::time::Duration;

use orrery_proto::{Choice, Field, FieldKind, Surface, SurfaceKind, TextStyle};

use super::{FlowError, Flows};

/// How long `!command` may run before it is stopped.
const SHELL_TIMEOUT: Duration = Duration::from_secs(120);
/// How much of a command's output is shown, and handed to the model.
const SHELL_MAX_LINES: usize = 200;
/// How much of `!command`'s output is kept, per stream.
const SHELL_OUTPUT_BYTES: u64 = 4 << 20;

/// `/compact`'s argument: a leading bare number is how many recent turns stay,
/// and everything else is the prompt (decision 0120 §2).
fn parse_compact(arg: Option<&str>) -> (Option<u32>, Option<String>) {
    let arg = arg.unwrap_or_default().trim();
    let (first, rest) = arg.split_once(char::is_whitespace).unwrap_or((arg, ""));
    match first.parse::<u32>() {
        Ok(keep) => (
            Some(keep),
            Some(rest.trim().to_owned()).filter(|r| !r.is_empty()),
        ),
        Err(_) => (None, Some(arg.to_owned()).filter(|a| !a.is_empty())),
    }
}

/// What `/compact` says of how it came out.
fn compact_said(answer: orrery_kernel::CompactAnswer) -> Result<String, FlowError> {
    match answer {
        orrery_kernel::CompactAnswer::Nothing => {
            Ok("nothing to compact yet: the history is this message\n".to_owned())
        }
        orrery_kernel::CompactAnswer::Unavailable => Err(FlowError::Said(
            "there is no compactor without a model: /providers sets one up".to_owned(),
        )),
        // The marker says how it went, in the thread.
        _ => Ok(String::new()),
    }
}

/// How many sessions `/resume` lists: each one's log is read for its title.
const RESUME_LISTED: usize = 30;
/// A session's title when no run ever started in it.
const NO_PROMPT: &str = "(no prompt)";

/// A session as `/resume` lists it.
struct Listed {
    id: orrery_proto::SessionId,
    /// Its first prompt's first line.
    title: String,
    /// Its last entry, in unix milliseconds.
    at: i64,
    turns: u64,
}

/// `s` as a row, or `None` when nothing ran in it (decision 0028 §3).
async fn listed(
    store: &std::sync::Arc<dyn orrery_session::SessionStore>,
    s: &orrery_session::SessionSummary,
) -> Option<Listed> {
    let entries = store.entries(s.session, None).await.unwrap_or_default();
    let first = entries.iter().find_map(|e| match &e.kind {
        orrery_session::EntryKind::RunStart { input, .. } => Some(input.as_str()),
        _ => None,
    });
    if s.turns == 0 && first.is_none() {
        return None;
    }
    Some(Listed {
        id: s.session,
        title: first.map_or_else(|| NO_PROMPT.to_owned(), title_of),
        at: entries.last().map_or(s.created_at, |e| e.at),
        turns: s.turns,
    })
}

/// A prompt's first non-empty line, at most 60 characters.
fn title_of(prompt: &str) -> String {
    let line = prompt
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or(NO_PROMPT);
    if line.chars().count() <= 60 {
        return line.to_owned();
    }
    line.chars().take(59).chain(['…']).collect()
}

/// A session id short enough to read and still unambiguous: its time part.
fn short(id: &str) -> &str {
    id.get(..13).unwrap_or(id)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// `ms` ago, as the picker says it: `just now`, `5m ago`, `3h ago`, `2d ago`.
fn ago(ms: i64) -> String {
    match ms.max(0) / 1000 {
        0..60 => "just now".to_owned(),
        s @ 60..3600 => format!("{}m ago", s / 60),
        s @ 3600..86_400 => format!("{}h ago", s / 3600),
        s => format!("{}d ago", s / 86_400),
    }
}

impl Flows {
    /// `/new`: a fresh conversation. The old one stays in the store.
    pub(super) async fn new_conversation(&self) -> Result<String, FlowError> {
        let workspace = self.config.workspace.display().to_string();
        let profile = self
            .config
            .profile
            .clone()
            .unwrap_or_else(|| "default".to_owned());
        self.switcher
            .new_conversation(&workspace, &profile)
            .await
            .map_err(|e| FlowError::Said(e.to_string()))?;
        self.publisher.ui_session(self.switcher.session_id());
        Ok(
            "New conversation: same model, no history. The previous one is kept; `orrery session list` shows it.\n"
                .to_owned(),
        )
    }

    /// `/resume [id]`: carry on another session of this workspace in place of
    /// this one. The picker is the catalog's `resume` element (L2·22).
    pub(super) async fn resume(&self, arg: Option<&str>) -> Result<String, FlowError> {
        // A turn is refused before this runs; sub-agents can outlive one.
        if self.switcher.busy() {
            return Err(FlowError::Said(
                "a run is still working (its sub-agents included): finish or stop this turn first with Esc, then `/resume`".to_owned(),
            ));
        }
        let said = |e: orrery_session::SessionError| FlowError::Said(e.to_string());
        let store = std::sync::Arc::clone(self.switcher.harness().store());
        let current = self.switcher.session_id();
        let all = store.list_sessions().await.map_err(said)?;
        let here = all
            .iter()
            .find(|s| s.session.to_string() == current)
            .map(|s| s.workspace.clone());
        let now = now_ms();
        let picked = match arg.map(str::trim).filter(|a| !a.is_empty()) {
            Some(prefix) => {
                let choice = orrery_harness::resume::SessionChoice::Resume(prefix.to_owned());
                let (id, _) = orrery_harness::resume::choose(&store, &choice, "", "")
                    .await
                    .map_err(said)?;
                let found = match all.iter().find(|s| s.session == id) {
                    Some(s) => listed(&store, s).await,
                    None => None,
                };
                found.unwrap_or(Listed {
                    id,
                    title: NO_PROMPT.to_owned(),
                    at: now,
                    turns: 0,
                })
            }
            None => {
                let mut rows = Vec::new();
                for s in all.iter().filter(|s| {
                    s.session.to_string() != current
                        && here.as_ref().is_none_or(|w| &s.workspace == w)
                }) {
                    if rows.len() == RESUME_LISTED {
                        break;
                    }
                    if let Some(row) = listed(&store, s).await {
                        rows.push(row);
                    }
                }
                if rows.is_empty() {
                    return Ok(
                        "No other session in this workspace to resume: this is the only one.\n"
                            .to_owned(),
                    );
                }
                let items: Vec<serde_json::Value> = rows
                    .iter()
                    .map(|r| {
                        serde_json::json!({
                            "title": r.title,
                            "branch": short(&r.id.to_string()),
                            "at": ago(now - r.at),
                            // shortcut: a session's cost is not summed here; sum its usage entries if people ask.
                            "cost": "$ —",
                            "turns": r.turns.to_string(),
                        })
                    })
                    .collect();
                let values: Vec<String> = rows.iter().map(|r| r.id.to_string()).collect();
                let labels: Vec<String> = rows
                    .iter()
                    .map(|r| {
                        format!(
                            "{} · {} · {} turns · {}",
                            r.title,
                            ago(now - r.at),
                            r.turns,
                            short(&r.id.to_string())
                        )
                    })
                    .collect();
                let value = self
                    .ask_element(
                        "resume",
                        "resume",
                        serde_json::json!({ "items": items, "selected": 0 }),
                        &values,
                        &labels,
                        "Resume",
                    )
                    .await?;
                rows.into_iter()
                    .find(|r| r.id.to_string() == value)
                    .ok_or_else(|| FlowError::Said(format!("`{value}` is not a session listed")))?
            }
        };
        let id = picked.id.to_string();
        if id == current {
            return Ok("That is the session in use: nothing to switch.\n".to_owned());
        }
        self.switcher
            .harness()
            .resume_conversation(picked.id)
            .await
            .map_err(said)?;
        self.publisher.ui_session(self.switcher.session_id());
        Ok(format!(
            "── resumed · {} · {} ──\n\nThe model has its {} turns from your next message. They are not drawn here: `orrery session show {}` prints them.\n",
            picked.title,
            ago(now - picked.at),
            picked.turns,
            short(&id),
        ))
    }

    /// `/mcp`: the servers declared, and adding or removing one.
    pub(super) async fn mcp(&self, arg: Option<&str>) -> Result<String, FlowError> {
        let action = match arg.map(|a| a.split_whitespace().collect::<Vec<_>>()) {
            Some(words) if words.first() == Some(&"add") => "add".to_owned(),
            Some(words) if words.first() == Some(&"resources") => {
                return self.mcp_resources().await;
            }
            Some(words) if words.first() == Some(&"read") => {
                return match (words.get(1), words.get(2)) {
                    (Some(server), Some(uri)) => self.mcp_read(server, uri).await,
                    _ => Err(FlowError::Said(
                        "usage: /mcp read <server> <uri> · /mcp resources lists them".to_owned(),
                    )),
                };
            }
            Some(words) if words.first() == Some(&"remove") => {
                if let Some(name) = words.get(1) {
                    return self.mcp_remove(Some(name)).await;
                }
                "remove".to_owned()
            }
            _ => {
                // The design's MCP view (element L2·25): one row per server.
                self.show_element("mcp-servers", "mcp", self.mcp_element()?);
                self.choose(
                    "MCP servers",
                    vec![
                        choice("add", "+ add a server"),
                        choice("remove", "− remove a server"),
                        choice("done", "done"),
                    ],
                    Some("done".to_owned()),
                )
                .await?
            }
        };
        match action.as_str() {
            "add" => self.mcp_add().await,
            "remove" => self.mcp_remove(None).await,
            _ => Ok(String::new()),
        }
    }

    /// `/mcp resources`: what every server offers to read (decision 0084 §4).
    async fn mcp_resources(&self) -> Result<String, FlowError> {
        let listed = self.switcher.harness().mcp_resources().await;
        if listed.is_empty() {
            return Ok("No MCP server offers resources.".to_owned());
        }
        Ok(listed
            .iter()
            .map(|r| {
                let server = r.ext.as_str().trim_start_matches("mcp.");
                let what = if r.resource.name.is_empty() {
                    &r.resource.description
                } else {
                    &r.resource.name
                };
                format!("/mcp read {server} {}  {what}", r.resource.uri)
            })
            .collect::<Vec<_>>()
            .join(
                "
",
            ))
    }

    /// `/mcp read <server> <uri>`: the resource's text, as the server gave it.
    async fn mcp_read(&self, server: &str, uri: &str) -> Result<String, FlowError> {
        let read = self
            .switcher
            .harness()
            .mcp_read(server, uri)
            .await
            .map_err(|why| {
                FlowError::Said(format!("could not read `{uri}` from `{server}`: {why}"))
            })?;
        Ok(resource_text(&read))
    }

    /// The servers as the MCP view draws them: name, transport, whether this
    /// session connected it.
    fn mcp_element(&self) -> Result<serde_json::Value, FlowError> {
        let resolved = self.config.resolve()?;
        let mut names: Vec<String> = Vec::new();
        for key in resolved.values.keys_under("mcp_servers") {
            if let Some(name) = key.split('.').nth(1)
                && !names.iter().any(|n| n == name)
            {
                names.push(name.to_owned());
            }
        }
        let servers: Vec<serde_json::Value> = names
            .iter()
            .map(|name| {
                let http = resolved
                    .values
                    .str(&format!("mcp_servers.{name}.url"))
                    .is_some();
                let live = self.switcher.mcp_live(name);
                serde_json::json!({
                    "name": name,
                    "transport": if http { "http" } else { "stdio" },
                    "state": if live { "ok" } else { "off" },
                    "detail": if live { "connected" } else { "not connected: `orrery mcp tools` says why" },
                })
            })
            .collect();
        Ok(serde_json::json!({ "servers": servers, "selected": 0 }))
    }

    /// One line per declared server, and whether this session connected it.
    #[allow(
        dead_code,
        reason = "the text listing, for a client without the MCP view"
    )]
    fn mcp_listing(&self) -> Result<String, FlowError> {
        let resolved = self.config.resolve()?;
        let mut names: Vec<String> = Vec::new();
        for key in resolved.values.keys_under("mcp_servers") {
            if let Some(name) = key.split('.').nth(1)
                && !names.iter().any(|n| n == name)
            {
                names.push(name.to_owned());
            }
        }
        if names.is_empty() {
            return Ok("No MCP servers are declared.".to_owned());
        }
        let mut out = String::from("MCP servers:");
        for name in names {
            let command = resolved
                .values
                .str(&format!("mcp_servers.{name}.command"))
                .unwrap_or("(no command)");
            let args = resolved
                .values
                .strings(&format!("mcp_servers.{name}.args"))
                .join(" ");
            let live = if self.mcp_at_start.contains(&name) {
                "connected"
            } else {
                "restart to connect"
            };
            out.push_str(&format!("\n  {name}  {command} {args}  ({live})"));
        }
        Ok(out)
    }

    async fn mcp_add(&self) -> Result<String, FlowError> {
        let answer = self
            .ask(Surface::new(SurfaceKind::Form {
                fields: vec![
                    text_field("name", "Name", true),
                    text_field(
                        "command",
                        "Command (e.g. npx -y @modelcontextprotocol/server-filesystem .)",
                        true,
                    ),
                ],
                submit: "Add".to_owned(),
            }))
            .await?;
        let name = field(&answer, "name");
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(FlowError::Said(format!(
                "`{name}` is not a server name: letters, digits, `-` and `_`"
            )));
        }
        let mut words = split_command(&field(&answer, "command"));
        if words.is_empty() {
            return Err(FlowError::Said(
                "a server needs a command to start it".to_owned(),
            ));
        }
        let command = words.remove(0);
        let mut user = self.config.user_config()?;
        user.set_mcp_server(&name, &command, &words);
        user.save()?;
        self.reload_tools().await?;
        let now = if self.switcher.mcp_live(&name) {
            "Its tools reach the next message.".to_owned()
        } else {
            format!("It did not connect: `orrery mcp tools {name}` says why.")
        };
        Ok(format!(
            "Added MCP server **{name}** (`{command} {}`) to `{}`. {now}\n",
            words.join(" "),
            user.path().display()
        ))
    }

    /// Build the tool registry again over the MCP servers the layers declare
    /// now: the next message sees the change. Extensions installed meanwhile
    /// stay unattached (decision 0108).
    async fn reload_tools(&self) -> Result<(), FlowError> {
        self.apply_tools(false).await.map(|_| ())
    }

    async fn mcp_remove(&self, only: Option<&str>) -> Result<String, FlowError> {
        let mut user = self.config.user_config()?;
        let declared = user.mcp_servers();
        let name = match only {
            Some(name) => name.to_owned(),
            None if declared.is_empty() => {
                return Ok(format!(
                    "No MCP servers are declared in `{}`; one declared by a workspace is that workspace's to remove.\n",
                    user.path().display()
                ));
            }
            None => {
                let choices = declared
                    .iter()
                    .map(|(name, command, args)| {
                        choice(name, &format!("{name}  {command} {}", args.join(" ")))
                    })
                    .collect();
                self.choose("Remove which server?", choices, None).await?
            }
        };
        if !user.remove_mcp_server(&name) {
            return Err(FlowError::Said(format!(
                "`{name}` is not declared in `{}`",
                user.path().display()
            )));
        }
        user.save()?;
        self.reload_tools().await?;
        Ok(format!(
            "Removed MCP server **{name}**. Its tools are gone from the next message.\n"
        ))
    }

    /// `/skills`: the skills the model is given, and adding one.
    pub(super) async fn skills(&self, arg: Option<&str>) -> Result<String, FlowError> {
        let add = match arg {
            Some(a) if a.trim_start().starts_with("add") => true,
            _ => {
                // The design's skills manager (element L2·26).
                self.show_element("skills-list", "skills", self.skills_element()?);
                self.choose(
                    "Skills",
                    vec![choice("add", "+ add a skill"), choice("done", "done")],
                    Some("done".to_owned()),
                )
                .await?
                    == "add"
            }
        };
        if !add {
            return Ok(String::new());
        }
        let answer = self
            .ask(Surface::new(SurfaceKind::Form {
                fields: vec![
                    text_field("name", "Name (lowercase, e.g. commit-message)", true),
                    text_field("description", "When to use it (one line)", true),
                    text_field("body", "Instructions (optional)", false),
                ],
                submit: "Add".to_owned(),
            }))
            .await?;
        let name = field(&answer, "name");
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            return Err(FlowError::Said(format!(
                "`{name}` is not a skill name: lowercase letters, digits and `-`"
            )));
        }
        let description = field(&answer, "description");
        let body = match field(&answer, "body") {
            b if b.is_empty() => format!("# {name}\n\n{description}\n"),
            b => format!("# {name}\n\n{b}\n"),
        };
        let dir = self.skills_dir()?.join(&name);
        let path = dir.join("SKILL.md");
        if path.exists() {
            return Err(FlowError::Said(format!(
                "a skill named `{name}` already exists at `{}`",
                path.display()
            )));
        }
        std::fs::create_dir_all(&dir)
            .map_err(|e| FlowError::Said(format!("{}: {e}", dir.display())))?;
        let text = format!("---\nname: {name}\ndescription: {description}\n---\n\n{body}");
        std::fs::write(&path, text)
            .map_err(|e| FlowError::Said(format!("{}: {e}", path.display())))?;
        // The user layer is where discovery looks for `skills/`, and only a
        // layer whose file exists is walked: make sure it is there.
        let user = self.config.user_config()?;
        if !user.path().exists() {
            user.save()?;
        }
        let loaded = self.reload_skills()?;
        Ok(format!(
            "Added skill **{name}** at `{}`. The model is given {loaded} skill(s) from the next message.\n",
            path.display()
        ))
    }

    /// `~/.orrery/skills`.
    fn skills_dir(&self) -> Result<PathBuf, FlowError> {
        self.config
            .user_dir
            .as_ref()
            .map(|d| d.join("skills"))
            .ok_or_else(|| {
                FlowError::Said("there is no home directory to keep skills in".to_owned())
            })
    }

    /// Discover again and hand the result to the kernel. The count it gave.
    fn reload_skills(&self) -> Result<usize, FlowError> {
        let resolved = self.config.resolve()?;
        let found = crate::cmd::skills::discover_in(&resolved);
        let visible = found.skills.for_agent("main").len();
        for note in found.problem_notes() {
            self.publisher.note(&note);
        }
        self.switcher.set_skills(found.skills.all().to_vec());
        Ok(visible)
    }

    /// `/skills`, each as it stands: `loaded`, `in the index`, `name only` or
    /// `you only`, and the index's share of the window (decision 0117 §7).
    fn skills_element(&self) -> Result<serde_json::Value, FlowError> {
        // A skill that will not parse has no row: it is said here, with its file.
        let found = crate::cmd::skills::discover_in(&self.config.resolve()?);
        for note in found.problem_notes() {
            self.publisher.note(&note);
        }
        let (states, window) = self.switcher.skill_states();
        let items: Vec<serde_json::Value> = states
            .iter()
            .map(|(s, state)| {
                serde_json::json!({
                    "name": s.name,
                    "version": s.description,
                    "state": state.word(),
                })
            })
            .collect();
        let name_only = states
            .iter()
            .filter(|(_, s)| *s == orrery_harness::skills::SkillState::NameOnly)
            .count();
        let budget = (window as f64 * self.skills_share()) as u64;
        let note = (window > 0).then(|| {
            let mut note = format!("index within {budget} tokens");
            if name_only > 0 {
                note.push_str(&format!(" · {name_only} name only"));
            }
            note
        });
        Ok(serde_json::json!({ "items": items, "selected": 0, "note": note }))
    }

    fn skills_share(&self) -> f64 {
        self.config.resolve().map_or(0.01, |r| {
            orrery_harness::config::skills_index_share(&r.values, &r.profile.name)
        })
    }

    /// `/compact [N] [prompt]` (decision 0120 §2): a bare number keeps that many
    /// recent turns word for word, and everything else is the prompt. During a
    /// turn it waits for the turn to end, and Esc takes it back.
    pub(super) async fn compact(&self, arg: Option<&str>) -> Result<String, FlowError> {
        let (keep, prompt) = parse_compact(arg);
        let cancel = self.question_cancel();
        if self.switcher.busy() {
            const WAITING: &str = "compact-waiting";
            self.publisher.ui_notice(
                WAITING,
                orrery_proto::Node::new(orrery_proto::NodeKind::Element {
                    el: "compact".to_owned(),
                    props: serde_json::json!({
                        "state": "running",
                        "busy": "/compact waits for this turn to end · esc takes it back",
                    }),
                }),
            );
            while self.switcher.busy() {
                tokio::select! {
                    () = cancel.cancelled() => {
                        self.publisher.ui_drop(WAITING);
                        return Err(FlowError::Cancelled);
                    }
                    () = tokio::time::sleep(std::time::Duration::from_millis(200)) => {}
                }
            }
            self.publisher.ui_drop(WAITING);
        }
        let answer = self
            .switcher
            .compact(keep, prompt, cancel)
            .await
            .map_err(|e| FlowError::Said(e.to_string()))?;
        compact_said(answer)
    }

    /// `/context`: what fills the window, by part, and what is loaded, cleared
    /// and what the top last changed for (decision 0115 §7).
    pub(super) async fn context(&self, _arg: Option<&str>) -> Result<String, FlowError> {
        let report = self
            .switcher
            .context_report()
            .await
            .map_err(|e| FlowError::Said(e.to_string()))?;
        let resolved = self.config.resolve()?;
        let model = self
            .switcher
            .current()
            .map(|(_, model)| model)
            .unwrap_or_default();
        self.show_element(
            "context-view",
            "context",
            crate::cmd::context::element(&report, &model, &resolved),
        );
        Ok(String::new())
    }

    #[allow(
        dead_code,
        reason = "the text listing, for a client without the skills view"
    )]
    fn skills_listing(&self) -> Result<String, FlowError> {
        let resolved = self.config.resolve()?;
        let found = crate::cmd::skills::discover_in(&resolved);
        let visible = found.skills.for_agent("main");
        if visible.is_empty() {
            return Ok("No skills yet. A skill is a SKILL.md the model is told about, and reads when it applies.".to_owned());
        }
        let mut out = String::from("Skills the model is given:");
        for skill in visible {
            out.push_str(&format!("\n  {}  {}", skill.name, skill.description));
        }
        Ok(out)
    }

    /// `/profile [new | edit <name> | use <name>]` (decision 0060 §4): the
    /// profiles, and writing one. Writes `[profile.<name>]` keys in the user
    /// layer and nothing else, so a hand edit of the same keys is the same.
    pub(super) async fn profile(&self, arg: Option<&str>) -> Result<String, FlowError> {
        let words: Vec<&str> = arg.unwrap_or_default().split_whitespace().collect();
        let resolved = self.config.resolve()?;
        let names = orrery_config::profile::names(&resolved.values);
        let action = match words.first() {
            Some(a) => (*a).to_owned(),
            None => {
                let current = resolved.profile.name.as_str();
                let listing: Vec<String> = names
                    .iter()
                    .map(|n| {
                        if n == current {
                            format!("{n} (in use)")
                        } else {
                            n.clone()
                        }
                    })
                    .collect();
                self.say(
                    &format!("Profiles: {}", listing.join(", ")),
                    TextStyle::Muted,
                );
                self.choose(
                    "Profiles",
                    vec![
                        choice("new", "+ new profile"),
                        choice("edit", "edit a profile"),
                        choice("use", "use a profile"),
                        choice("done", "done"),
                    ],
                    Some("done".to_owned()),
                )
                .await?
            }
        };
        let named = match (action.as_str(), words.get(1)) {
            ("edit" | "use", Some(n)) => Some((*n).to_owned()),
            ("edit" | "use", None) => {
                let choices = names.iter().map(|n| choice(n, n)).collect();
                Some(self.choose("Which profile?", choices, None).await?)
            }
            _ => None,
        };
        match (action.as_str(), named) {
            ("new", _) => self.profile_form(None).await,
            ("edit", Some(name)) => self.profile_form(Some(&name)).await,
            ("use", Some(name)) => {
                if !names.contains(&name) {
                    return Err(FlowError::Said(format!(
                        "there is no profile `{name}`: `/profile new` writes one"
                    )));
                }
                // Decision 0061: the key is the choice, so a hand edit is the same.
                let mut user = self.config.user_config()?;
                user.set_key(
                    orrery_config::profile::PROFILES_DEFAULT_KEY,
                    &toml::Value::String(name.clone()).to_string(),
                )?;
                user.save()?;
                Ok(format!(
                    "New sessions run **{name}** (`[profiles] default` in `{}`). This session keeps the profile it started with; `orrery --profile <name>` overrides it for one run.\n",
                    user.path().display()
                ))
            }
            ("done", _) => Ok(String::new()),
            (other, _) => Err(FlowError::Said(format!(
                "`/profile {other}`: use `/profile new`, `/profile edit <name>` or `/profile use <name>`"
            ))),
        }
    }

    /// The new/edit form, saved as `[profile.<name>]` keys.
    async fn profile_form(&self, editing: Option<&str>) -> Result<String, FlowError> {
        let resolved = self.config.resolve()?;
        let names = orrery_config::profile::names(&resolved.values);
        let now = editing
            .map(|n| orrery_config::profile::select(&resolved.values, Some(n)))
            .transpose()?;
        let with = |mut f: Field, default: String| {
            f.default = (!default.is_empty()).then_some(default);
            f
        };
        let mut fields = Vec::new();
        if editing.is_none() {
            fields.push(text_field("name", "Name (letters, digits, - and _)", true));
        }
        let now_ref = now.as_ref();
        fields.push(with(
            text_field("model", "Model (optional)", false),
            now_ref.and_then(|p| p.model.clone()).unwrap_or_default(),
        ));
        fields.push(with(
            text_field(
                "extensions",
                "Extensions, comma-separated (an MCP server is mcp.<name>)",
                false,
            ),
            now_ref.map(|p| p.extensions.join(", ")).unwrap_or_default(),
        ));
        fields.push(with(
            text_field("skills", "Skills, comma-separated", false),
            now_ref.map(|p| p.skills.join(", ")).unwrap_or_default(),
        ));
        fields.push(with(
            text_field("env", "Environment, comma-separated NAME=$VAR", false),
            now_ref
                .map(|p| {
                    p.env
                        .iter()
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default(),
        ));
        let answer = self
            .ask(Surface::new(SurfaceKind::Form {
                fields,
                submit: "Save".to_owned(),
            }))
            .await?;
        let name = editing.map_or_else(|| field(&answer, "name"), str::to_owned);
        if editing.is_none()
            && names.contains(&name)
            && name != orrery_config::profile::DEFAULT_PROFILE
        {
            return Err(FlowError::Said(format!(
                "a profile named `{name}` exists: `/profile edit {name}` changes it"
            )));
        }
        let mut user = self.config.user_config()?;
        for (key, raw) in profile_keys(&name, &answer)? {
            match raw {
                Some(raw) => user.set_key(&key, &raw)?,
                None => {
                    user.unset_key(&key)?;
                }
            }
        }
        user.save()?;
        Ok(format!(
            "Saved profile **{name}** to `{}` (`[profile.{name}]`). `orrery --profile {name}` starts a session on it; `orrery profile show {name}` prints it.\n",
            user.path().display()
        ))
    }

    /// `!command`: run it in the workspace, show what it printed, and hand the
    /// output to the model with the next message.
    pub(super) async fn shell(&self, line: Option<&str>) -> Result<String, FlowError> {
        let line = line.unwrap_or_default().trim().to_owned();
        if line.is_empty() {
            return Err(FlowError::Said(
                "`!` runs a command: `!git status`".to_owned(),
            ));
        }
        // The broker's contained spawn, not a bare `Command`: on Windows a
        // job object holds the whole tree, so Esc ends `cmd`'s grandchildren
        // (`ping -t`, a dev server) with it instead of orphaning them.
        // A shell line, handed to `cmd` as typed: quotes reach it unescaped
        // (plan 33 part A), so `!echo "hi"` prints `"hi"`.
        let spec = orrery_broker::SpawnSpec::shell(line.as_str())
            .cwd(self.config.cwd.as_ref().unwrap_or(&self.config.workspace));
        let child = orrery_broker::Child::spawn(&spec, SHELL_TIMEOUT, SHELL_OUTPUT_BYTES, None)
            .map_err(|e| FlowError::Said(format!("could not run `{line}`: {e}")))?;
        let cancel = self.cancel_token();
        // Dropping the wait is what stops it: the child goes, and its tree
        // with it.
        let output = tokio::select! {
            out = child.wait() => match out {
                Ok(out) if out.timed_out => return Err(FlowError::Said(format!(
                    "`{line}` ran past {}s and was stopped", SHELL_TIMEOUT.as_secs()
                ))),
                Ok(out) => out,
                Err(e) => return Err(FlowError::Said(format!("could not run `{line}`: {e}"))),
            },
            () = cancel.cancelled() => return Err(FlowError::Cancelled),
        };
        let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
        let err = String::from_utf8_lossy(&output.stderr);
        if !err.trim().is_empty() {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&err);
        }
        let lines: Vec<&str> = text.lines().collect();
        let shown = if lines.len() > SHELL_MAX_LINES {
            format!(
                "{}\n… {} more lines",
                lines[..SHELL_MAX_LINES].join("\n"),
                lines.len() - SHELL_MAX_LINES
            )
        } else {
            lines.join("\n")
        };
        let status = output
            .code
            .map_or_else(|| "stopped".to_owned(), |c| format!("exit {c}"));
        let mut surface = Surface::new(SurfaceKind::Text {
            value: format!("$ {line}\n{shown}\n({status})"),
            style: Some(TextStyle::Code),
        });
        surface.id = Some(orrery_proto::SurfaceId::new());
        surface.status = Some(if output.code == Some(0) {
            orrery_proto::Status::Done
        } else {
            orrery_proto::Status::Failed
        });
        self.publisher.surface(surface);
        self.note(format!(
            "I ran `{line}` in the workspace ({status}). It printed:\n```\n{shown}\n```"
        ));
        Ok(String::new())
    }
}

fn choice(value: &str, label: &str) -> Choice {
    Choice {
        value: value.to_owned(),
        label: label.to_owned(),
    }
}

fn text_field(name: &str, label: &str, required: bool) -> Field {
    Field {
        name: name.to_owned(),
        label: label.to_owned(),
        kind: FieldKind::Text {},
        required,
        default: None,
    }
}

/// One form field's answer, trimmed.
fn field(answer: &serde_json::Value, name: &str) -> String {
    answer
        .get(name)
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

/// The keys `/profile new | edit` writes for `name` from its form: `Some`
/// sets one (TOML text), `None` removes one. The whole of what the flow does,
/// so a hand edit of the same keys is the same profile (decision 0003).
fn profile_keys(
    name: &str,
    answer: &serde_json::Value,
) -> Result<Vec<(String, Option<String>)>, FlowError> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(FlowError::Said(format!(
            "`{name}` is not a profile name: letters, digits, `-` and `_`"
        )));
    }
    let at = |k: &str| format!("profile.{name}.{k}");
    let quoted = |v: &str| toml::Value::String(v.to_owned()).to_string();
    let list = |k: &str| {
        let items: Vec<String> = field(answer, k)
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(quoted)
            .collect();
        (
            at(k),
            (!items.is_empty()).then(|| format!("[{}]", items.join(", "))),
        )
    };
    let model = field(answer, "model");
    let mut keys = vec![
        (at("model"), (!model.is_empty()).then(|| quoted(&model))),
        list("extensions"),
        list("skills"),
        // The env is replaced whole: what the form leaves out goes.
        (at("env"), None),
    ];
    for pair in field(answer, "env")
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        let Some((var, value)) = pair.split_once('=') else {
            return Err(FlowError::Said(format!(
                "`{pair}` is not NAME=$VAR: write the variable's name, e.g. GITHUB_TOKEN=$GITHUB_TOKEN"
            )));
        };
        let var = var.trim();
        if var.is_empty() || !var.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(FlowError::Said(format!(
                "`{var}` is not a variable name: letters, digits and `_`"
            )));
        }
        keys.push((at(&format!("env.{var}")), Some(quoted(value.trim()))));
    }
    Ok(keys)
}

/// A command line as words: whitespace splits, double quotes group.
fn split_command(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut word));
                    any = false;
                }
            }
            c => {
                word.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(word);
    }
    out
}

/// What `resources/read` answered, as text: each content's `text`, a blob
/// named by its type and size.
pub(crate) fn resource_text(read: &serde_json::Value) -> String {
    read["contents"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| match c["text"].as_str() {
            Some(text) => text.to_owned(),
            None => format!(
                "[{} · {} bytes of base64]",
                c["mimeType"].as_str().unwrap_or("binary"),
                c["blob"].as_str().map_or(0, str::len)
            ),
        })
        .collect::<Vec<_>>()
        .join(
            "
",
        )
}

#[cfg(test)]
mod tests {
    use super::{
        FlowError, ago, compact_said, parse_compact, profile_keys, short, split_command, title_of,
    };

    /// `/resume`'s rows: a prompt's first line, an age, an id short enough to type.
    #[test]
    fn resume_rows_say_the_first_line_its_age_and_a_short_id() {
        assert_eq!(title_of("\n  fix the build \nand more"), "fix the build");
        assert_eq!(title_of(&"x".repeat(80)).chars().count(), 60);
        assert_eq!(title_of("   "), "(no prompt)");
        assert_eq!(ago(-5), "just now");
        assert_eq!(ago(5 * 60_000), "5m ago");
        assert_eq!(ago(3 * 3_600_000), "3h ago");
        assert_eq!(ago(2 * 86_400_000), "2d ago");
        assert_eq!(
            short("019a7f3c-1b2e-7000-8000-000000000000"),
            "019a7f3c-1b2e"
        );
        assert_eq!(short("abc"), "abc");
    }

    /// Decision 0120 §2: a bare number keeps turns, and everything else is the prompt.
    #[test]
    fn compact_takes_a_number_then_a_prompt() {
        let prompt = |s: &str| Some(s.to_owned());
        assert_eq!(parse_compact(None), (None, None));
        assert_eq!(parse_compact(Some("   ")), (None, None));
        assert_eq!(parse_compact(Some("8")), (Some(8), None));
        assert_eq!(parse_compact(Some(" keep it ")), (None, prompt("keep it")));
        assert_eq!(
            parse_compact(Some("8  keep it ")),
            (Some(8), prompt("keep it"))
        );
        // Not a bare number: the whole line is the prompt, the number kept in it.
        assert_eq!(parse_compact(Some("-1 x")), (None, prompt("-1 x")));
        assert_eq!(parse_compact(Some("8x y")), (None, prompt("8x y")));
        assert_eq!(
            parse_compact(Some("99999999999 y")),
            (None, prompt("99999999999 y"))
        );
    }

    /// Decision 0120: `/compact` with no compactor says what to do.
    #[test]
    fn compact_with_no_compactor_names_the_fix() {
        use orrery_kernel::CompactAnswer;
        let Err(FlowError::Said(said)) = compact_said(CompactAnswer::Unavailable) else {
            panic!("a refusal");
        };
        assert!(said.contains("/providers"), "{said}");
        assert!(
            compact_said(CompactAnswer::Nothing)
                .unwrap()
                .contains("nothing to compact")
        );
        let failed = CompactAnswer::Failed { why: "w".into() };
        assert_eq!(compact_said(failed).unwrap(), "", "the marker says it");
    }

    /// The flow's keys, written by hand, are the same profile (decision 0003).
    #[test]
    fn the_profile_form_writes_keys_a_hand_edit_reproduces() {
        let answer = serde_json::json!({
            "model": "m1",
            "extensions": "git, mcp.jira",
            "skills": "",
            "env": "GITHUB_TOKEN=$GITHUB_TOKEN, REGION=eu",
        });
        let keys = profile_keys("work", &answer).expect("keys");
        let dir = tempfile::tempdir().unwrap();
        let mut user =
            orrery_config::edit::UserConfig::open(dir.path().join("config.toml")).unwrap();
        for (k, v) in &keys {
            match v {
                Some(v) => user.set_key(k, v).unwrap(),
                None => {
                    user.unset_key(k).unwrap();
                }
            }
        }
        let flowed = user.render();
        let by_hand = "[profile.work]\nmodel = \"m1\"\nextensions = [\"git\", \"mcp.jira\"]\n\
                       [profile.work.env]\nGITHUB_TOKEN = \"$GITHUB_TOKEN\"\nREGION = \"eu\"\n";
        let a: toml::Table = toml::from_str(&flowed).unwrap();
        let b: toml::Table = toml::from_str(by_hand).unwrap();
        assert_eq!(a, b, "{flowed}");
        assert!(profile_keys("no spaces", &answer).is_err());
        assert!(profile_keys("w", &serde_json::json!({ "env": "NOEQUALS" })).is_err());
    }

    #[test]
    fn a_command_line_splits_on_spaces_and_keeps_quoted_words() {
        assert_eq!(
            split_command(r#"npx -y "@scope/server files" ."#),
            ["npx", "-y", "@scope/server files", "."]
        );
        assert!(split_command("   ").is_empty());
    }
}
