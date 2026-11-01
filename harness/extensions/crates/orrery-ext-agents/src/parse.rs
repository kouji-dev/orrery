//! One agent file: front matter between `---` lines, then the body — the
//! agent's system prompt (decision 0021).
//!
//! The front matter is the small YAML subset agent files use — `key: value`
//! scalars, inline lists (`[a, b]`), block lists (`- a`) and comma strings
//! (`Read, Grep`, as Claude Code writes them) — not YAML. Anything else fails
//! naming the file, the line and the key, rather than half-loading.

use std::collections::BTreeMap;
use std::path::Path;

use orrery_ext_api::offer::SpawnContext;
use orrery_proto::{GrantSpec, RoleAgentDef};

/// An agent file, parsed.
#[derive(Clone, Debug, PartialEq)]
pub struct AgentFile {
    /// What is registered: its body is `prompt`, the agent's system prompt.
    pub def: RoleAgentDef,
    /// Per tool, the command patterns it may run, from `tool(patterns)`.
    pub allow: BTreeMap<String, Vec<String>>,
    /// What it starts from, when the file says (decision 0021); `None`
    /// leaves it to the extension, which briefs it (decision 0026).
    pub context: Option<SpawnContext>,
}

/// Why a file is not an agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    /// Where, as `file:line`.
    pub at: String,
    /// What was wrong, with the fix.
    pub message: String,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.at, self.message)
    }
}

const KEYS: [&str; 7] = [
    "name",
    "description",
    "tools",
    "model",
    "effort",
    "grant",
    "context",
];

/// Claude Code's tool names, and what they are called here.
const RENAMED: [(&str, &str); 7] = [
    ("Read", "builtin.read"),
    ("Write", "builtin.write"),
    ("Edit", "builtin.edit"),
    ("Bash", "builtin.bash"),
    ("Grep", "builtin.grep"),
    ("Glob", "builtin.glob"),
    ("LS", "builtin.glob"),
];

/// Parse `text`, read from `file`.
///
/// # Errors
///
/// A missing front matter, an unknown key, a missing description or a tool
/// named the way another harness names it — each naming the file and line.
pub fn parse(file: &Path, text: &str) -> Result<AgentFile, ParseError> {
    let at = |line: usize| format!("{}:{line}", file.display());
    let fail = |line: usize, message: String| ParseError {
        at: at(line),
        message,
    };
    let lines: Vec<&str> = text.lines().collect();
    if lines.first().map(|l| l.trim()) != Some("---") {
        return Err(fail(
            1,
            "no front matter: start the file with `---`, then `name:` and `description:`".into(),
        ));
    }
    let Some(end) = lines
        .iter()
        .skip(1)
        .position(|l| l.trim() == "---")
        .map(|i| i + 1)
    else {
        return Err(fail(
            1,
            "the front matter never ends: close it with a `---` line".into(),
        ));
    };
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();

    let mut fields: BTreeMap<&str, (usize, Vec<String>)> = BTreeMap::new();
    let mut i = 1;
    while i < end {
        let line = lines[i];
        let n = i + 1;
        i += 1;
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            return Err(fail(n, format!("`{}` is not `key: value`", line.trim())));
        };
        let key = key.trim();
        let Some(known) = KEYS.iter().find(|k| **k == key) else {
            return Err(fail(
                n,
                format!("unknown key `{key}`: use {}", KEYS.join(", ")),
            ));
        };
        let value = value.trim();
        let values = if value.is_empty() {
            // A block list follows.
            let mut items = Vec::new();
            while i < end {
                let Some(item) = lines[i].trim_start().strip_prefix("- ") else {
                    break;
                };
                items.push(unquote(item.trim()));
                i += 1;
            }
            items
        } else if key == "tools" {
            let inner = value
                .strip_prefix('[')
                .and_then(|v| v.strip_suffix(']'))
                .unwrap_or(value);
            split_top(inner)
                .into_iter()
                .map(|t| unquote(&t))
                .filter(|t| !t.is_empty())
                .collect()
        } else {
            vec![unquote(value)]
        };
        fields.insert(known, (n, values));
    }

    let one = |k: &str| fields.get(k).and_then(|(_, v)| v.first().cloned());
    let name = one("name").unwrap_or(stem);
    let Some(description) = one("description").filter(|d| !d.is_empty()) else {
        return Err(fail(
            2,
            format!(
                "`{name}` has no `description:` — the model that delegates reads it to choose this agent"
            ),
        ));
    };
    let mut def = RoleAgentDef::named(name).described(description);
    if let Some(model) = one("model") {
        def = def.on_model(model);
    }
    if let Some(effort) = one("effort") {
        def = def.with_effort(effort);
    }
    if let Some((line, v)) = fields.get("grant") {
        def.grant = serde_json::from_str::<GrantSpec>(&v.join(" "))
            .map_err(|e| fail(*line, format!("`grant` is a JSON GrantSpec: {e}")))?;
    }
    let mut allow = BTreeMap::new();
    if let Some((line, tools)) = fields.get("tools") {
        let mut seen = Vec::new();
        for entry in tools {
            let (tool, patterns) = match entry.split_once('(') {
                Some((t, rest)) => {
                    let Some(inner) = rest.strip_suffix(')') else {
                        return Err(fail(
                            *line,
                            format!("`{entry}`: close the allowlist with `)`"),
                        ));
                    };
                    (t.trim().to_owned(), Some(split_top(inner)))
                }
                None => (entry.trim().to_owned(), None),
            };
            if !tool.contains('.') && tool != "*" {
                let hint = RENAMED.iter().find(|(cc, _)| *cc == tool).map_or_else(
                    || "tools are `<extension>.<tool>`, e.g. `builtin.read`".to_owned(),
                    |(_, ours)| format!("here it is `{ours}`"),
                );
                return Err(fail(*line, format!("no tool `{tool}`: {hint}")));
            }
            if let Some(p) = patterns {
                allow.insert(tool.clone(), p);
            }
            seen.push(tool);
        }
        def = def.seeing(seen);
    }
    let context = match fields.get("context") {
        Some((line, v)) => Some(
            SpawnContext::parse(v.first().map_or("", String::as_str))
                .map_err(|e| fail(*line, e))?,
        ),
        None => None,
    };
    let body = lines[end + 1..].join("\n").trim().to_owned();
    if !body.is_empty() {
        def = def.prompted(body);
    }
    Ok(AgentFile {
        def,
        allow,
        context,
    })
}

/// Split at commas not inside parentheses or brackets.
fn split_top(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (mut depth, mut cur) = (0i32, String::new());
    for c in s.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ',' if depth == 0 => {
                out.push(cur.trim().to_owned());
                cur.clear();
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_owned());
    }
    out
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    s.strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .or_else(|| s.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
        .unwrap_or(s)
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(text: &str) -> Result<AgentFile, ParseError> {
        parse(Path::new("agents/code-reviewer.md"), text)
    }

    #[test]
    fn a_full_agent_file_parses() {
        let got = p("---\nname: code-reviewer\ndescription: Reviews a change\ntools: [builtin.read, builtin.bash(readonly)]\nmodel: small\neffort: low\n---\nYou are a code reviewer.\n")
            .unwrap();
        assert_eq!(got.def.name, "code-reviewer");
        assert_eq!(got.def.description.as_deref(), Some("Reviews a change"));
        assert_eq!(got.def.tools, vec!["builtin.read", "builtin.bash"]);
        assert_eq!(got.def.model.as_deref(), Some("small"));
        assert_eq!(got.def.effort.as_deref(), Some("low"));
        assert_eq!(got.def.prompt.as_deref(), Some("You are a code reviewer."));
        assert_eq!(got.allow["builtin.bash"], vec!["readonly"]);
    }

    #[test]
    fn claude_code_shapes_parse_the_name_defaults_to_the_file() {
        let got = p("---\ndescription: \"Reviews\"\ntools: builtin.read, builtin.grep\n---\nbody")
            .unwrap();
        assert_eq!(got.def.name, "code-reviewer");
        assert_eq!(got.def.tools, vec!["builtin.read", "builtin.grep"]);
        let block = p("---\ndescription: x\ntools:\n  - builtin.read\n  - builtin.bash(git diff *, git log *)\n---\n").unwrap();
        assert_eq!(block.allow["builtin.bash"], vec!["git diff *", "git log *"]);
        assert_eq!(block.def.prompt, None);
    }

    #[test]
    fn mistakes_fail_naming_the_file_line_and_key() {
        let e = p("---\ndescription: x\ncolor: red\n---\n").unwrap_err();
        assert_eq!(e.at, "agents/code-reviewer.md:3");
        assert!(e.message.contains("unknown key `color`"), "{e}");
        let e = p("---\nname: x\n---\n").unwrap_err();
        assert!(e.message.contains("no `description:`"), "{e}");
        let e = p("---\ndescription: x\ntools: Read, Grep\n---\n").unwrap_err();
        assert!(
            e.message
                .contains("no tool `Read`: here it is `builtin.read`"),
            "{e}"
        );
        assert!(
            p("just a body")
                .unwrap_err()
                .message
                .contains("no front matter")
        );
        assert!(
            p("---\ndescription: x\n")
                .unwrap_err()
                .message
                .contains("never ends")
        );
    }

    /// Decision 0021: the header may say what the agent starts from.
    #[test]
    fn a_context_is_read_and_a_wrong_one_is_named() {
        let head = "---\nname: r\ndescription: d\n";
        assert_eq!(
            p(&format!("{head}---\nbody")).unwrap().context,
            None,
            "unsaid: the extension's default"
        );
        assert_eq!(
            p(&format!("{head}context: fork\n---\nbody"))
                .unwrap()
                .context,
            Some(SpawnContext::Fork)
        );
        let e = p(&format!("{head}context: forked\n---\nbody")).unwrap_err();
        assert!(
            e.to_string().contains("code-reviewer.md:4")
                && e.message.contains("fresh, fork or summary"),
            "{e}"
        );
    }
}
