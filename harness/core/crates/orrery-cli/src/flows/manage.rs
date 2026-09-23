//! The commands that manage a session's surroundings rather than its model:
//! `/providers`, `/logout`, `/mcp`, `/skills` and `!command`.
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

impl Flows {
    /// `/new`: a fresh conversation. The old one stays in the store.
    pub(super) async fn new_conversation(&self) -> Result<String, FlowError> {
        let workspace = self.config.workspace.display().to_string();
        let profile = self.config.profile.clone().unwrap_or_else(|| "default".to_owned());
        self.switcher
            .new_conversation(&workspace, &profile)
            .await
            .map_err(|e| FlowError::Said(e.to_string()))?;
        Ok(
            "New conversation: same model, no history. The previous one is kept; `orrery session list` shows it.\n"
                .to_owned(),
        )
    }

    /// `/providers`: every provider this build has, whether it is set up, in
    /// use, and holds a key.
    pub(super) async fn providers(&self) -> Result<String, FlowError> {
        let resolved = self.config.resolve()?;
        let set_up: Vec<String> =
            orrery_harness::configured_providers(&resolved.values, &resolved.profile.name)
                .into_iter()
                .map(|(id, _)| id)
                .collect();
        let in_use = self.switcher.current().map(|(id, _)| id);
        let mut out = String::from("| provider | set up | key | what it is |\n|---|---|---|---|\n");
        for def in orrery_harness::features::providers() {
            if def.id == "fixture" {
                continue;
            }
            let standing = if in_use.as_deref() == Some(def.id.as_str()) {
                "in use"
            } else if set_up.contains(&def.id) {
                "yes"
            } else {
                ""
            };
            let key = if def.auth.is_none() {
                "none needed"
            } else if self.holds_key(&def).await {
                "set"
            } else {
                "missing"
            };
            out.push_str(&format!(
                "| {} | {standing} | {key} | {} |\n",
                def.id, def.label
            ));
        }
        out.push_str("\n`/login <provider>` sets one up · `/logout <provider>` forgets its key\n");
        Ok(out)
    }

    /// Whether a provider that takes a key has one, stored or in the
    /// environment.
    async fn holds_key(&self, def: &orrery_ext_api::def::ProviderDef) -> bool {
        if def
            .vars
            .iter()
            .any(|v| std::env::var(v.name).is_ok_and(|value| !value.trim().is_empty()))
        {
            return true;
        }
        let store = orrery_harness::features::grant_store_for(
            self.switcher.state_dir(),
            &def.grant,
            def.vars,
        );
        store.has(&def.grant).await.unwrap_or(false)
    }

    /// `/logout [provider]`: forget a stored key.
    pub(super) async fn logout(&self, only: Option<&str>) -> Result<String, FlowError> {
        let mut signed_in = Vec::new();
        for def in orrery_harness::features::providers() {
            if def.auth.is_some() && self.holds_key(&def).await {
                signed_in.push(def);
            }
        }
        let id = match only {
            Some(id) => id.to_owned(),
            None if signed_in.is_empty() => {
                return Ok(
                    "No provider holds a key; there is nothing to sign out of.\n".to_owned(),
                );
            }
            None => {
                let choices = signed_in
                    .iter()
                    .map(|d| Choice {
                        value: d.id.clone(),
                        label: format!("{} — {}", d.id, d.label),
                    })
                    .collect();
                self.choose("Sign out of which provider?", choices, None)
                    .await?
            }
        };
        let auth = orrery_harness::features::named_auth(
            &id,
            &orrery_ext_api::def::ProviderSettings::new(),
            self.switcher.state_dir(),
        )
        .map_err(|e| FlowError::Said(e.to_string()))?;
        auth.logout().await?;
        // A key in the environment is not ours to forget, and would sign the
        // next request anyway: say so rather than claim a sign-out.
        let from_env = orrery_harness::features::provider(&id)
            .into_iter()
            .flat_map(|d| d.vars.iter().map(|v| v.name))
            .find(|name| std::env::var(name).is_ok_and(|v| !v.trim().is_empty()));
        Ok(match from_env {
            Some(var) => format!(
                "Forgot the stored key for **{id}**. `{var}` is still set in the environment, and is still used.\n"
            ),
            None => format!("Signed out of **{id}**; its stored key is gone.\n"),
        })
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
                self.say(&self.mcp_listing()?, TextStyle::Plain);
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

    /// One line per declared server, and whether this session connected it.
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
                self.say(&self.skills_listing()?, TextStyle::Plain);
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
        let mut command = if cfg!(windows) {
            let mut c = tokio::process::Command::new("cmd");
            c.arg("/C").arg(&line);
            c
        } else {
            let mut c = tokio::process::Command::new("sh");
            c.arg("-c").arg(&line);
            c
        };
        command
            .current_dir(&self.config.workspace)
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true);
        let cancel = self.cancel_token();
        let output = tokio::select! {
            out = tokio::time::timeout(SHELL_TIMEOUT, command.output()) => match out {
                Ok(Ok(out)) => out,
                Ok(Err(e)) => return Err(FlowError::Said(format!("could not run `{line}`: {e}"))),
                Err(_) => return Err(FlowError::Said(format!(
                    "`{line}` ran past {}s and was stopped", SHELL_TIMEOUT.as_secs()
                ))),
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
            .status
            .code()
            .map_or_else(|| "stopped".to_owned(), |c| format!("exit {c}"));
        let mut surface = Surface::new(SurfaceKind::Text {
            value: format!("$ {line}\n{shown}\n({status})"),
            style: Some(TextStyle::Code),
        });
        surface.id = Some(orrery_proto::SurfaceId::new());
        surface.status = Some(if output.status.success() {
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
