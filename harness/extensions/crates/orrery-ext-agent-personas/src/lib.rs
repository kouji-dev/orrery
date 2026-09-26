//! Decision 0013: agent personas are Markdown files, and this extension is the
//! adapter that reads them and hands them to the agent API.
//!
//! - **Where:** `~/.orrery/agents/*.md` and `<workspace>/.orrery/agents/*.md`
//!   (found by discovery, closest layer's per name — the workspace's only in
//!   a trusted workspace), plus the folders `dirs` names.
//! - **Registers:** each persona as an agent definition (`ctx.agent`); a
//!   prompt section naming them for the model that delegates; a narrowing
//!   policy per tool allowlist (`builtin.bash(readonly)`); the `/agents`
//!   command.
//! - **Never widens:** a persona's tools and grant narrow at spawn; an
//!   allowlist can refuse a call, never allow one the engine refused.
//!
//! Core parses no persona file.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod parse;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::offer::{ActionCtx, ActionDef, ActionError, ActionHandler, ExtCtx, PolicyHandler};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_proto::{ExtId, Outcome};
use serde_json::Value;

pub use parse::{ParseError, Persona, parse};

/// The extension's id.
pub const ID: &str = "agent-personas";

const MANIFEST: &str = include_str!("../orrery.toml");

/// The commands `readonly` allows: ones that only read. Anything chained,
/// piped or redirected is refused whatever the pattern.
pub const READONLY: [&str; 22] = [
    "ls", "ls *", "dir", "dir *", "pwd", "cat *", "head *", "tail *", "wc *", "grep *", "rg *",
    "find *", "tree", "tree *", "git status", "git status *", "git diff", "git diff *", "git log *",
    "git show *", "git blame *", "Get-Content *",
];

/// Its parameters, from `[extensions.agent-personas]`, plus what the harness
/// adds: the files discovery found and the workspace.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// More folders of `*.md` personas. A relative one starts at the
    /// workspace. A name the layers already define is not replaced.
    #[serde(default)]
    pub dirs: Vec<String>,
    /// Found by discovery (added by the harness).
    #[serde(default, rename = "$found")]
    pub found: Vec<Found>,
    /// The workspace (added by the harness).
    #[serde(default, rename = "$workspace")]
    pub workspace: Option<String>,
}

/// One persona file discovery found.
#[derive(Debug, serde::Deserialize)]
pub struct Found {
    /// Its path.
    pub path: String,
    /// The layer it came from: `user`, `workspace`, …
    #[serde(default)]
    pub layer: String,
}

/// The extension.
#[derive(Debug, Default, Clone, Copy)]
pub struct AgentPersonas;

/// One persona as `/agents` lists it.
#[derive(Clone, Debug)]
struct Listed {
    name: String,
    from: String,
    description: String,
    tools: Vec<String>,
}

/// Every persona file to read, in order, each with where it came from.
fn files(config: &Config) -> Vec<(PathBuf, String)> {
    let mut out: Vec<(PathBuf, String)> = config
        .found
        .iter()
        .map(|f| (PathBuf::from(&f.path), f.layer.clone()))
        .collect();
    let base = config.workspace.as_deref().map(PathBuf::from);
    for dir in &config.dirs {
        let dir = PathBuf::from(dir);
        let dir = match (&base, dir.is_relative()) {
            (Some(b), true) => b.join(dir),
            _ => dir,
        };
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let mut extra: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "md"))
            .collect();
        extra.sort();
        let label = dir.display().to_string();
        for p in extra {
            let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned());
            let taken = out
                .iter()
                .any(|(q, _)| q.file_stem().map(|s| s.to_string_lossy().into_owned()) == stem);
            if !taken {
                out.push((p, label.clone()));
            }
        }
    }
    out
}

/// A command matches a pattern: `*` is anything, the rest is literal.
fn matches(pattern: &str, command: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == command;
    }
    let mut rest = command;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            let Some(r) = rest.strip_prefix(part) else { return false };
            rest = r;
        } else if i + 1 == parts.len() {
            return rest.ends_with(part);
        } else {
            let Some(at) = rest.find(part) else { return false };
            rest = &rest[at + part.len()..];
        }
    }
    true
}

/// What chains, pipes or redirects: never under an allowlist, since `ls; rm`
/// would otherwise pass as `ls *`.
fn chains(command: &str) -> bool {
    ["&&", "||", ";", "|", ">", "<", "`", "$(", "\n"]
        .iter()
        .any(|m| command.contains(m))
}

/// A persona's tool allowlists, as a policy on the agents spawned as it.
struct Allowlist {
    persona: String,
    /// Per tool, the expanded patterns and how they were written.
    tools: BTreeMap<String, (Vec<String>, String)>,
}

impl Allowlist {
    /// Whether `agent` was spawned as this persona: `code-reviewer-2`.
    fn is_mine(&self, agent: &str) -> bool {
        agent
            .strip_prefix(&self.persona)
            .and_then(|r| r.strip_prefix('-'))
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    }
}

impl PolicyHandler for Allowlist {
    fn deny(&self, _subject: &str, _tool: &str, _input: &Value) -> Option<String> {
        None
    }

    fn deny_for(&self, agent: &str, _subject: &str, tool: &str, input: &Value) -> Option<String> {
        if !self.is_mine(agent) {
            return None;
        }
        let (patterns, written) = self.tools.get(tool)?;
        let command = input
            .get("command")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        let refuse = || {
            Some(format!(
                "`{}` may run `{tool}` only for: {written}",
                self.persona
            ))
        };
        if chains(command) {
            return refuse();
        }
        if command.starts_with("find ") && (command.contains("-delete") || command.contains("-exec")) {
            return refuse();
        }
        if patterns.iter().any(|p| matches(p, command)) {
            None
        } else {
            refuse()
        }
    }
}

/// `/agents`: the personas this harness has.
struct List(Arc<Vec<Listed>>);

#[async_trait]
impl ActionHandler for List {
    async fn call(&self, _args: Value, _ctx: &ActionCtx) -> Result<Value, ActionError> {
        Ok(Value::String(listing(&self.0)))
    }
}

fn listing(listed: &[Listed]) -> String {
    if listed.is_empty() {
        return concat!(
            "No agents yet. Put one in ~/.orrery/agents/<name>.md or .orrery/agents/<name>.md:\n",
            "  ---\n",
            "  name: code-reviewer\n",
            "  description: Reviews a change for bugs. Use after code changes.\n",
            "  tools: [builtin.read, builtin.grep, builtin.bash(readonly)]\n",
            "  ---\n",
            "  You are a code reviewer…"
        )
        .to_owned();
    }
    let rows: Vec<[String; 4]> = std::iter::once(["AGENT".into(), "FROM".into(), "TOOLS".into(), "WHAT IT DOES".into()])
        .chain(listed.iter().map(|l| {
            let tools = if l.tools.is_empty() { "(the spawner's)".to_owned() } else { l.tools.join(", ") };
            [l.name.clone(), l.from.clone(), tools, l.description.clone()]
        }))
        .collect();
    let width = |c: usize| rows.iter().map(|r| r[c].chars().count()).max().unwrap_or(0);
    let (a, b, c) = (width(0), width(1), width(2));
    rows.iter()
        .map(|r| format!("{:<a$}  {:<b$}  {:<c$}  {}", r[0], r[1], r[2], r[3]))
        .collect::<Vec<_>>()
        .join("\n")
}

fn activation(message: String) -> HostError {
    HostError::Load {
        ext: ExtId::new(ID).expect("a literal ext id"),
        stage: orrery_proto::LoadStage::Activate,
        message,
    }
}

/// Read every persona file, in order: the first of a name wins.
///
/// # Errors
///
/// The first file that is not a persona, naming it.
pub fn read_all(config: &Config) -> Result<Vec<(Persona, String, PathBuf)>, String> {
    let mut out: Vec<(Persona, String, PathBuf)> = Vec::new();
    for (path, from) in files(config) {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let persona = parse(Path::new(&path), &text).map_err(|e| e.to_string())?;
        if out.iter().any(|(p, _, _)| p.def.name == persona.def.name) {
            continue;
        }
        out.push((persona, from, path));
    }
    Ok(out)
}

#[async_trait]
impl NativeExtension for AgentPersonas {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-ext-agent-personas/orrery.toml"
    }

    fn tools(&self) -> Vec<ToolDef> {
        Vec::new()
    }

    async fn register(&self, ctx: &ExtCtx) -> Result<(), HostError> {
        // Declared in config.toml, or it offers nothing (decision 0010).
        if !ctx.declared() {
            return Ok(());
        }
        let config: Config = ctx.config().map_err(|e| activation(e.to_string()))?;
        let personas = read_all(&config).map_err(activation)?;
        let bad = |e: orrery_ext_api::offer::RegisterError| activation(e.to_string());
        let mut listed = Vec::new();
        for (persona, from, _) in personas {
            let def = persona.def;
            if !persona.allow.is_empty() {
                let tools = persona
                    .allow
                    .iter()
                    .map(|(tool, written)| {
                        let expanded: Vec<String> = written
                            .iter()
                            .flat_map(|p| {
                                if p == "readonly" {
                                    READONLY.iter().map(|s| (*s).to_owned()).collect()
                                } else {
                                    vec![p.clone()]
                                }
                            })
                            .collect();
                        (tool.clone(), (expanded, written.join(", ")))
                    })
                    .collect();
                ctx.policy(
                    &format!("allowlist:{}", def.name),
                    Arc::new(Allowlist { persona: def.name.clone(), tools }),
                )
                .map_err(bad)?
                .keep();
            }
            listed.push(Listed {
                name: def.name.clone(),
                from,
                description: def.description.clone().unwrap_or_default(),
                tools: persona
                    .allow
                    .keys()
                    .fold(def.tools.clone(), |mut t, k| {
                        if let Some(slot) = t.iter_mut().find(|x| *x == k) {
                            slot.push_str(&format!("({})", persona.allow[k].join(", ")));
                        }
                        t
                    }),
            });
            ctx.agent(def).map_err(bad)?.keep();
        }
        if !listed.is_empty() {
            let mut section = String::from(
                "Agents you can delegate to, by name — spawn_agents(agent=\"<name>\", tasks=[…]):",
            );
            for l in &listed {
                section.push_str(&format!("\n- {}: {}", l.name, l.description));
            }
            ctx.prompt_section("agents", section).map_err(bad)?.keep();
        }
        let listed = Arc::new(listed);
        ctx.expose("list", ActionDef::new("The agent personas this harness has", Arc::new(List(listed))))
            .map_err(bad)?
            .keep();
        ctx.command("agents", "The agent personas you can delegate to", "list")
            .map_err(bad)?
            .keep();
        Ok(())
    }

    async fn call(&self, tool: &str, _input: Value, _ctx: &CallCtx) -> Result<Outcome, HostError> {
        Err(HostError::NoSuchTool {
            ext: ExtId::new(ID).expect("a literal ext id"),
            tool: tool.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_ext_api::offer::{Caller, ExtRegistry};
    use serde_json::json;

    const REVIEWER: &str = "---\nname: code-reviewer\ndescription: Reviews a change\ntools: [builtin.read, builtin.bash(readonly)]\n---\nYou are a code reviewer.\n";

    fn home(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        dir
    }

    async fn loaded(params: Value) -> (Arc<ExtRegistry>, Result<(), HostError>) {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::new(reg.clone(), ID, params);
        let r = AgentPersonas.register(&ctx).await;
        (reg, r)
    }

    #[tokio::test]
    async fn it_registers_each_persona_its_section_command_and_allowlist() {
        let dir = home(&[("code-reviewer.md", REVIEWER), ("notes.txt", "no")]);
        let found = json!([{ "path": dir.path().join("code-reviewer.md").display().to_string(), "layer": "user" }]);
        let (reg, r) = loaded(json!({ "$found": found })).await;
        r.unwrap();
        let def = reg.agent_definition("code-reviewer").unwrap();
        assert_eq!(def.prompt.as_deref(), Some("You are a code reviewer."));
        assert_eq!(def.tools, vec!["builtin.read", "builtin.bash"]);
        let sections = reg.prompt_sections();
        assert!(sections.iter().any(|(_, _, t)| t.contains("- code-reviewer: Reviews a change")), "{sections:?}");
        let (_, _, commands) = reg.show(ID).unwrap();
        assert_eq!(commands[0].name, "agents");
        let said = reg.call(&Caller::Person, ID, "list", json!({})).await.unwrap();
        assert!(said.as_str().unwrap().contains("builtin.bash(readonly)"), "{said}");

        let policy = reg.policies().into_iter().find(|(e, _)| e == ID).unwrap().1;
        let bash = |cmd: &str, agent: &str| policy.deny_for(agent, "agent", "builtin.bash", &json!({ "command": cmd }));
        assert_eq!(bash("git diff HEAD~1", "code-reviewer-1"), None);
        let no = bash("rm -rf target", "code-reviewer-1").unwrap();
        assert!(no.contains("`code-reviewer` may run `builtin.bash` only for: readonly"), "{no}");
        assert!(bash("ls; rm -rf .", "code-reviewer-1").is_some(), "a chain is refused");
        assert!(bash("find . -delete", "code-reviewer-1").is_some());
        assert_eq!(bash("rm -rf target", "main"), None, "only agents spawned as the persona");
        assert_eq!(bash("rm -rf target", "code-reviewer-x"), None);

        reg.unload(ID);
        assert!(reg.agent_definitions().is_empty(), "unloading removes every persona");
        assert!(reg.policies().is_empty(), "…and its allowlists");
    }

    #[tokio::test]
    async fn dirs_add_folders_without_replacing_a_layers_persona() {
        let layer = home(&[("code-reviewer.md", REVIEWER)]);
        let extra = home(&[
            ("code-reviewer.md", "---\ndescription: shadow\n---\n"),
            ("writer.md", "---\ndescription: Writes docs\n---\nYou write."),
        ]);
        let found = json!([{ "path": layer.path().join("code-reviewer.md").display().to_string(), "layer": "workspace" }]);
        let (reg, r) = loaded(json!({ "$found": found, "dirs": [extra.path().display().to_string()] })).await;
        r.unwrap();
        assert_eq!(reg.agent_definition("code-reviewer").unwrap().description.as_deref(), Some("Reviews a change"));
        assert_eq!(reg.agent_definition("writer").unwrap().prompt.as_deref(), Some("You write."));
    }

    #[tokio::test]
    async fn a_bad_file_fails_the_load_naming_it_and_nothing_stays() {
        let dir = home(&[("bad.md", "---\ncolor: red\n---\n")]);
        let found = json!([{ "path": dir.path().join("bad.md").display().to_string(), "layer": "user" }]);
        let (_, r) = loaded(json!({ "$found": found })).await;
        let e = r.unwrap_err().to_string();
        assert!(e.contains("bad.md:2") && e.contains("unknown key `color`"), "{e}");
    }

    #[tokio::test]
    async fn with_no_personas_agents_says_where_to_put_one() {
        let (reg, r) = loaded(json!({})).await;
        r.unwrap();
        let said = reg.call(&Caller::Person, ID, "list", json!({})).await.unwrap();
        assert!(said.as_str().unwrap().contains("~/.orrery/agents/<name>.md"), "{said}");
        assert!(reg.prompt_sections().is_empty(), "no section to say nothing");
    }

    #[tokio::test]
    async fn undeclared_it_offers_nothing() {
        let reg = ExtRegistry::new();
        let ctx = ExtCtx::undeclared(reg.clone(), ID);
        AgentPersonas.register(&ctx).await.unwrap();
        assert!(reg.show(ID).is_none());
    }

    #[test]
    fn the_shipped_example_is_a_persona() {
        let text = include_str!("../examples/code-reviewer.md");
        let p = parse(Path::new("examples/code-reviewer.md"), text).unwrap();
        assert_eq!(p.def.name, "code-reviewer");
        assert_eq!(p.allow["builtin.bash"], vec!["readonly"]);
    }

    #[test]
    fn patterns_match_as_globs() {
        assert!(matches("git diff *", "git diff HEAD"));
        assert!(!matches("git diff *", "git push"));
        assert!(matches("ls", "ls"));
        assert!(!matches("ls", "ls -la"));
        assert!(matches("a*c*e", "abcde"));
    }
}
