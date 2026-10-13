//! The commands that manage a session's surroundings rather than its model:
//! `/new`, `/mcp`, `/skills` and `!command`. `/providers` has a module of its
//! own, `setup`.
//!
//! Same rules as the rest of [`super`]: each runs in the host as a run of its
//! own, asks with surfaces, and writes only the user layer. What each can and
//! cannot do *live* is said in its answer rather than left to be discovered:
//! a skill reaches the next message; an MCP server connects when a session
//! starts, so adding one says to restart.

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

    /// `/mcp`: the servers declared, and adding or removing one.
    pub(super) async fn mcp(&self, arg: Option<&str>) -> Result<String, FlowError> {
        let action = match arg.map(|a| a.split_whitespace().collect::<Vec<_>>()) {
            Some(words) if words.first() == Some(&"add") => "add".to_owned(),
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
                let live = self.mcp_at_start.contains(name);
                serde_json::json!({
                    "name": name,
                    "transport": if http { "http" } else { "stdio" },
                    "state": if live { "ok" } else { "off" },
                    "detail": if live { "connected" } else { "restart to connect" },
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
        Ok(format!(
            "Added MCP server **{name}** (`{command} {}`) to `{}`. Servers connect when a session starts: restart `orrery` to use its tools.\n",
            words.join(" "),
            user.path().display()
        ))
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
        Ok(format!(
            "Removed MCP server **{name}**. This session keeps what it connected until it ends.\n"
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
        let visible: Vec<_> = found
            .skills
            .for_agent("main")
            .into_iter()
            .cloned()
            .collect();
        self.switcher
            .set_skills(orrery_harness::skills::render(&visible));
        Ok(visible.len())
    }

    fn skills_element(&self) -> Result<serde_json::Value, FlowError> {
        let resolved = self.config.resolve()?;
        let found = crate::cmd::skills::discover_in(&resolved);
        let items: Vec<serde_json::Value> = found
            .skills
            .for_agent("main")
            .into_iter()
            .map(|s| serde_json::json!({ "name": s.name, "version": s.description, "state": "on" }))
            .collect();
        Ok(serde_json::json!({ "items": items, "selected": 0 }))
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
        let spec = orrery_broker::SpawnSpec::shell(line.as_str()).cwd(&self.config.workspace);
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

#[cfg(test)]
mod tests {
    use super::split_command;

    #[test]
    fn a_command_line_splits_on_spaces_and_keeps_quoted_words() {
        assert_eq!(
            split_command(r#"npx -y "@scope/server files" ."#),
            ["npx", "-y", "@scope/server files", "."]
        );
        assert!(split_command("   ").is_empty());
    }
}
