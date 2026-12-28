//! The built-in tool bundle: read, write, edit, bash, grep and glob, shipped as a first-party extension like any other.
//!
//! # There is no privileged path
//!
//! `builtin.read` is not a function the kernel calls. It is an extension with a
//! manifest, loaded by the `native` runtime, reached through
//! `Registry::dispatch`, checked by the policy engine and bounded by a
//! [`ToolBudget`](orrery_ext_api::ToolBudget) like anything a third party ships
//! (translation #14). The only difference is where the code was compiled.
//!
//! # Every ceiling is applied while the work happens
//!
//! §4.5's objective-5 complaint is that a limit checked *after* the fact has
//! already let the bytes into memory. So nothing here calls `read_to_end`:
//! [`read`](BuiltinTools) asks the broker for at most `output_bytes` at a time and
//! answers one page, naming the next, `grep` reads as much of each file,
//! and `bash`'s output is pumped by the broker with a closed pipe at the
//! ceiling.
//!
//! # Nothing goes around the broker, names included
//!
//! [`BrokerFacade`](orrery_ext_api::BrokerFacade) has six methods — list, read,
//! write, spawn, fetch, credential. `list` closed the gap wave 3 wrote down
//! here: `grep` and `glob` used to discover *names* with `std::fs::read_dir`,
//! around the broker, so a path a `read` would refuse could still be named in a
//! glob result. They now discover through the facade like everything else, and
//! a broker that offers no discovery is *reported* rather than walked around.
//! Adding the method was a non-breaking addition under `orrery-ext/1` (plan
//! 06, open question 3).
//!
//! Implementation plan: `harness/docs/plans/06-extension-host.md` (Task 4)

#![deny(missing_docs)]
#![forbid(unsafe_code)]

mod bash;
mod diff;
mod files;
mod lines;
mod path;
mod search;

use async_trait::async_trait;
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_platform::{Os, Shell};
use orrery_proto::{Aspect, CancelReason, Outcome, SurfaceKind};
use serde_json::Value;

/// The bundle's manifest, parsed by the same parser a third party's goes
/// through.
pub const MANIFEST: &str = include_str!("../orrery.toml");

/// The six tools.
#[derive(Debug, Default, Clone, Copy)]
pub struct BuiltinTools;

impl BuiltinTools {
    /// The bundle.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

/// A call that was told to stop before it did the work.
///
/// Worded the way the broker words one, so a tool that notices first and a
/// broker that notices first settle the same.
pub(crate) fn cancelled() -> Outcome {
    Outcome::Cancelled {
        reason: CancelReason::User,
    }
}

/// A tool call whose arguments did not make sense.
///
/// A **value**, not an error: the model wrote them and the model can fix them,
/// which is only possible if it is told what was wrong.
pub(crate) fn bad_input(message: impl std::fmt::Display) -> Outcome {
    Outcome::Failed {
        code: "invalid-input".to_owned(),
        message: message.to_string(),
    }
}

/// A successful outcome that both shows text and feeds it back.
pub(crate) fn text_outcome(ctx: &CallCtx, text: String) -> Outcome {
    let surface = ctx.ui.markdown(text.clone(), true);
    Outcome::Ok {
        surface: Some(surface),
        value: Some(serde_json::json!({ "text": text })),
    }
}

/// The string field `name`, or a `Failed` outcome saying which one is missing.
///
/// The `Err` half is an [`Outcome`], which clippy notes is a large variant to
/// carry in a `Result`. It stays: the alternative is a second error type that
/// every tool would then have to convert into an outcome, which is the
/// duplication `Outcome` exists to prevent, and this is one allocation per
/// malformed call rather than per call.
#[allow(clippy::result_large_err)]
pub(crate) fn string_arg(input: &Value, name: &str) -> Result<String, Outcome> {
    input
        .get(name)
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .ok_or_else(|| bad_input(format!("`{name}` is required and must be a string")))
}

/// The whole number `name`, at least `min`, or `None` when it was not given.
///
/// `700.0` is 700: models write it. Anything else is said, never dropped.
#[allow(clippy::result_large_err)]
pub(crate) fn whole_arg(input: &Value, name: &str, min: u64) -> Result<Option<u64>, Outcome> {
    let Some(given) = input.get(name) else {
        return Ok(None);
    };
    given
        .as_u64()
        .or_else(|| {
            given
                .as_f64()
                .filter(|n| *n >= 0.0 && n.fract() == 0.0)
                .map(|n| n as u64)
        })
        .filter(|n| *n >= min)
        .map(Some)
        .ok_or_else(|| {
            bad_input(format!(
                "`{name}` takes a whole number, {min} or more, not {given}"
            ))
        })
}

/// What `text` takes inside a JSON string, in bytes: how the kernel measures a
/// result. Counted, not written: a read asks it for each line.
pub(crate) fn json_len(text: &str) -> u64 {
    text.bytes()
        .map(|b| match b {
            b'"' | b'\\' | b'\n' | b'\r' | b'\t' | 0x08 | 0x0c => 2,
            0..=0x1f => 6,
            _ => 1,
        })
        .sum()
}

/// An argument that would do something else than asked if it were ignored.
fn refused_arg(tool: &str, input: &Value) -> Option<Outcome> {
    let set = |name: &str| {
        !matches!(
            input.get(name),
            None | Some(Value::Null | Value::Bool(false))
        )
    };
    match tool {
        "write" if set("append") => Some(bad_input(
            "write takes no `append`: it replaces the whole file, so nothing was written. \
             Use edit to add to a file, or write all of its new content.",
        )),
        "bash" => ["background", "run_in_background"]
            .into_iter()
            .find(|name| set(name))
            .map(|name| {
                bad_input(format!(
                    "bash takes no `{name}`: it waits for the command, so nothing was started. \
                     Start it with tasks.start instead."
                ))
            }),
        _ => None,
    }
}

/// The line that names the arguments `tool` does not take, if there are any.
fn ignored_line(def: &ToolDef, input: &Value) -> Option<String> {
    let takes = def.input_schema.get("properties")?.as_object()?;
    let ignored: Vec<String> = input
        .as_object()?
        .keys()
        .filter(|name| !takes.contains_key(*name))
        // Models trained on other tools send it with every command.
        .filter(|name| !(def.name == "bash" && *name == "description"))
        .map(|name| format!("`{name}`"))
        .collect();
    if ignored.is_empty() {
        return None;
    }
    let mut names = ignored.join(", ");
    // The model wrote them: a long name must not fill the result.
    if let Some((at, _)) = names.char_indices().nth(200) {
        names.truncate(at);
        names.push('…');
    }
    let takes: Vec<&str> = takes.keys().map(String::as_str).collect();
    Some(format!(
        "[ignored: {} takes no {names}. It takes {}]",
        def.name,
        takes.join(", ")
    ))
}

/// `outcome` with `line` in front of the text the model reads.
fn with_first_line(mut outcome: Outcome, line: &str) -> Outcome {
    match &mut outcome {
        Outcome::Ok { surface, value } => {
            if let Some(Value::String(text)) = value.as_mut().and_then(|v| v.get_mut("text")) {
                *text = format!("{line}\n{text}");
            }
            prefix_surface(surface.as_mut(), line);
        }
        Outcome::Truncated { surface, .. } => prefix_surface(surface.as_mut(), line),
        Outcome::Failed { message, .. } => *message = format!("{line}\n{message}"),
        _ => {}
    }
    outcome
}

fn prefix_surface(surface: Option<&mut orrery_proto::Surface>, line: &str) {
    if let Some(SurfaceKind::Markdown { value, .. }) = surface.map(|s| &mut s.kind) {
        *value = format!("{line}\n{value}");
    }
}

#[async_trait]
impl NativeExtension for BuiltinTools {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn manifest_path(&self) -> &str {
        "harness/extensions/crates/orrery-ext-tools-builtin/orrery.toml"
    }

    fn tools(&self) -> Vec<ToolDef> {
        vec![
            ToolDef::new("read")
                .described(
                    "Read a file, whole or some of its lines. When there is more than fits, \
                     its last line says which lines these are and the `offset` of the next ones.",
                )
                .with_schema(serde_json::json!({
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "The file to read." },
                        "offset": { "type": "integer", "minimum": 0, "description": "The line to start at, counted from 1 (default 1)." },
                        "limit": { "type": "integer", "minimum": 1, "description": "How many lines at most (default: as many as fit)." }
                    },
                    "required": ["path"]
                }))
                .requiring([Aspect::Read]),
            ToolDef::new("write")
                .described("Replace a file's contents. All-or-nothing.")
                .with_schema(serde_json::json!({
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "content": { "type": "string" }
                    },
                    "required": ["path", "content"]
                }))
                .atomic(true)
                .requiring([Aspect::Write]),
            ToolDef::new("edit")
                .described("Replace one run of text in a file with another. All-or-nothing.")
                .with_schema(serde_json::json!({
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "old_text": { "type": "string" },
                        "new_text": { "type": "string" },
                        "replace_all": { "type": "boolean" }
                    },
                    "required": ["path", "old_text", "new_text"]
                }))
                .atomic(true)
                .requiring([Aspect::Read, Aspect::Write]),
            ToolDef::new("bash")
                .described(bash::description())
                .with_schema(serde_json::json!({
                    "type": "object",
                    "properties": {
                        "command": {
                            "type": "string",
                            "description": Os::LINE_DESCRIPTION
                        },
                        "cwd": { "type": "string" },
                        "timeout_ms": {
                            "type": "integer",
                            "description": "Milliseconds before it is stopped: shorter or longer than the call's wall clock (5 minutes unless configured), which is the default."
                        }
                    },
                    "required": ["command"]
                }))
                .requiring([Aspect::Spawn]),
            ToolDef::new("grep")
                .described(
                    "Search one file whole, or the files under a directory, line by line, bounded per file. \
                     Skips `.git` and whatever `.gitignore` files inside the walk ignore. \
                     Paths come back relative to the workspace (to `path` when it is absolute).",
                )
                .with_schema(serde_json::json!({
                    "type": "object",
                    "properties": {
                        "pattern": {
                            "type": "string",
                            "description": "A Rust regex matched against each line (`wor.d` matches `world`); one that does not compile is searched as literal text."
                        },
                        "path": { "type": "string", "description": "The file or directory to search (default: the workspace)." },
                        "max_matches": { "type": "integer", "description": "How many matching lines to report (default 200, at most 1000)." }
                    },
                    "required": ["pattern"]
                }))
                .requiring([Aspect::Read]),
            ToolDef::new("glob")
                .described(
                    "List the files under a directory matching a glob. \
                     Skips `.git` and whatever `.gitignore` files inside the walk ignore. \
                     Paths come back relative to the workspace (to `path` when it is absolute).",
                )
                .with_schema(serde_json::json!({
                    "type": "object",
                    "properties": {
                        "pattern": { "type": "string", "description": "A glob matched against each path relative to `path`: `*.rs`, `src/**/*.ts`." },
                        "max_results": { "type": "integer", "description": "How many paths to list (default 200, at most 1000); the rest are counted" },
                        "path": { "type": "string", "description": "The directory to search (default: the workspace)." }
                    },
                    "required": ["pattern"]
                }))
                .requiring([Aspect::Read]),
        ]
    }

    async fn call(&self, tool: &str, input: Value, ctx: &CallCtx) -> Result<Outcome, HostError> {
        // A cancelled call does no work at all, in **every** tool.
        //
        // The ceiling and the denial are the broker's to enforce, but noticing
        // the token is the tool's own job: `PolicyBroker` checks it on `write`
        // and on nothing else, so without this a cancelled turn still read
        // files, still walked a tree and still started a process. Checked once
        // here rather than six times below, so a seventh tool inherits it —
        // and `grep`, the one that loops, checks again between files.
        if ctx.is_cancelled() {
            return Ok(cancelled());
        }
        if let Some(refused) = refused_arg(tool, &input) {
            return Ok(refused);
        }
        let ignored = self
            .tools()
            .iter()
            .find(|def| def.name == tool)
            .and_then(|def| ignored_line(def, &input));
        let outcome = match tool {
            "read" => {
                let reserved = ignored.as_ref().map_or(0, |line| json_len(line) + 2);
                files::read(input, ctx, reserved).await
            }
            "write" => files::write(input, ctx).await,
            "edit" => files::edit(input, ctx).await,
            "bash" => bash::run(input, ctx).await,
            "grep" => search::grep(input, ctx).await,
            "glob" => search::glob(input, ctx).await,
            other => {
                return Err(HostError::NoSuchTool {
                    ext: ctx.ext.clone(),
                    tool: other.to_owned(),
                });
            }
        };
        // Both halves are an [`Outcome`]: the `Err` side is how a tool stops
        // early with a refusal or a bad-input report, not a failure of the
        // harness to carry the call.
        let (Ok(outcome) | Err(outcome)) = outcome;
        Ok(match ignored {
            Some(line) => with_first_line(outcome, &line),
            None => outcome,
        })
    }
}

#[cfg(test)]
mod json_len_tests {
    #[test]
    fn it_is_what_the_json_takes() {
        for c in (0..=0x2fff_u32)
            .filter_map(char::from_u32)
            .chain(['日', '🦀'])
        {
            let json = serde_json::to_string(&c.to_string()).unwrap();
            assert_eq!(
                super::json_len(&c.to_string()),
                json.len() as u64 - 2,
                "{c:?}"
            );
        }
    }
}
