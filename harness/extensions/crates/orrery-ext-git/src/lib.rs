//! Git tools over gitoxide, reusing the knowledge in ade/src-tauri/src/git/.
//!
//! Five read-only verbs — `status`, `log`, `show`, `diff`, `blame` — over
//! gitoxide, and three write verbs — `commit`, `push`, `pr` — that run the
//! system `git` / `gh` through the broker. A first-party extension loaded
//! through `orrery-host` like any third-party one: the ledger shows it, a deny
//! rule disables it, `orrery ext test` runs it.
//!
//! # The write verbs are gated by permission, not by this crate
//!
//! `git.commit`, `git.push` and `git.pr` are asked by default and allowed only
//! when a layer names them (platform decision 0008 §4, harness decision 0041):
//!
//! ```toml
//! [permissions]
//! allow = ["tool(git.commit)"]
//! ask   = ["tool(git.push)", "tool(git.pr)"]
//! ```
//!
//! The check runs in `orrery-broker`'s gate before `call` is reached, so by the
//! time a write verb runs it has been allowed. What this crate adds is the
//! containment: the verbs `spawn` only `git` and `gh` (the manifest's
//! `spawn = ["git", "gh"]`), with arguments passed as an argv, never through a
//! shell, so a commit message cannot become a command.
//!
//! The worktree stays unwritable here — that is the difference between "this
//! can commit" and "this can edit", and the second is `builtin.write`'s job
//! under its own grant. Push and pull requests need credential helpers, SSH
//! agents and `gh auth`, which gitoxide does not speak; that is why they spawn.
//!
//! # How a policy check happens at all
//!
//! gitoxide opens the object database itself, with `std::fs`, which the broker
//! cannot mediate. So before any verb touches a repository, this bundle asks
//! the broker to read the repository marker — a real, policy-checked
//! [`Aspect::Read`](orrery_proto::Aspect) call against the path in question. A
//! **denial** stops the verb and becomes [`Outcome::Denied`]; anything else
//! (the marker is a directory, or does not exist) does not, because the probe
//! is asking "may I", not "is it there".
//!
//! # The person's own actions are a library, not tools
//!
//! What the node does when the **person** reads a file,
//! commits or pushes on a session's workspace (`workspace.read`,
//! `workspace.commit`, `workspace.push`, harness decision 0051). Plain
//! functions the node reaches through `orrery-harness`, not verbs of this
//! bundle: no policy token and no consent, because nobody is asking the
//! person's permission; the node audits each as the person's. They live in
//! core's `orrery-workspace` (plan 39 P9), which the node calls directly: an
//! extension never depends on an unpublished core crate (`cargo xtask deps-check`).
//!
//! Implementation plan: `harness/docs/plans/06-extension-host.md`

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod repo;

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use orrery_ext_api::{
    BrokerError, CallCtx, HostError, NativeExtension, ReadRequest, SpawnRequest, ToolDef,
};
use orrery_proto::{Aspect, Outcome};
use serde_json::{Value, json};

use crate::repo::GitError;

/// The manifest this extension ships, parsed by the same parser a third
/// party's is.
pub const MANIFEST: &str = include_str!("../orrery.toml");

/// How many commits `log` returns when the model does not say.
const DEFAULT_LOG_LIMIT: usize = 20;
/// The most it will return however large a number the model asks for. A log
/// with no ceiling is a context window spent on history.
const MAX_LOG_LIMIT: usize = 500;

/// The git bundle.
#[derive(Debug, Default, Clone, Copy)]
pub struct GitTools;

impl GitTools {
    /// The bundle.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

/// The repository a verb is about: the `repo` argument, or the workspace.
fn repo_arg(input: &Value) -> PathBuf {
    input
        .get("repo")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map_or_else(|| PathBuf::from("."), PathBuf::from)
}

/// Ask the broker whether this call may read inside `dir`.
///
/// Returns the refusal, when there is one. A missing file is not a refusal:
/// gitoxide will say so in its own words a moment later, and inventing a
/// second vocabulary for "there is no repository there" helps nobody.
async fn may_read(ctx: &CallCtx, dir: &Path) -> Option<Outcome> {
    // One byte. The probe is a permission question, not a read.
    match ctx.broker.read(ReadRequest::new(dir.join(".git"), 1)).await {
        Err(e @ BrokerError::Denied { .. }) | Err(e @ BrokerError::Cancelled { .. }) => {
            Some(e.into_outcome())
        }
        _ => None,
    }
}

/// The argv a write verb runs, or what is wrong with the input.
///
/// Pure, so the exact command a consent prompt shows and the one that runs are
/// one function's two readers.
fn write_command(tool: &str, input: &Value) -> Result<(&'static str, Vec<String>), String> {
    let text = |k: &str| {
        input
            .get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    match tool {
        "commit" => {
            let message = text("message").ok_or("`commit` needs a `message`")?;
            let mut args = vec!["commit".to_owned()];
            if input.get("all").and_then(Value::as_bool) == Some(true) {
                args.push("-a".to_owned());
            }
            args.extend(["-m".to_owned(), message]);
            let paths = strings(input, "paths");
            if !paths.is_empty() {
                args.push("--".to_owned());
                args.extend(paths);
            }
            Ok(("git", args))
        }
        "push" => {
            let mut args = vec!["push".to_owned()];
            match (text("remote"), text("branch")) {
                (Some(r), Some(b)) => args.extend([r, b]),
                (None, Some(b)) => args.extend(["origin".to_owned(), b]),
                (Some(r), None) => args.push(r),
                (None, None) => {}
            }
            Ok(("git", args))
        }
        "pr" => {
            let title = text("title").ok_or("`pr` needs a `title`")?;
            let mut args = vec![
                "pr".to_owned(),
                "create".to_owned(),
                "--title".to_owned(),
                title,
                "--body".to_owned(),
                text("body").unwrap_or_default(),
            ];
            if let Some(base) = text("base") {
                args.extend(["--base".to_owned(), base]);
            }
            Ok(("gh", args))
        }
        other => Err(format!("`{other}` is not a write verb")),
    }
}

fn strings(input: &Value, key: &str) -> Vec<String> {
    input
        .get(key)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// Run a write verb through the broker's `spawn`.
async fn write_verb(tool: &str, input: &Value, ctx: &CallCtx) -> Outcome {
    let (program, args) = match write_command(tool, input) {
        Ok(c) => c,
        Err(message) => {
            return Outcome::Failed {
                code: "bad_request".to_owned(),
                message,
            };
        }
    };
    let dir = repo_arg(input);
    let in_dir = |req: SpawnRequest| {
        if dir == Path::new(".") {
            req
        } else {
            req.in_dir(&dir)
        }
    };
    // `commit` of named paths stages them first, so a new file can be named.
    if tool == "commit" {
        let paths = strings(input, "paths");
        if !paths.is_empty() {
            let add = ["add".to_owned(), "--".to_owned()].into_iter().chain(paths);
            let result = ctx
                .broker
                .spawn(in_dir(SpawnRequest::new("git", add)))
                .await;
            if let Some(failed) = spawn_failed("git", &result) {
                return failed;
            }
        }
    }
    let result = ctx
        .broker
        .spawn(in_dir(SpawnRequest::new(program, args)))
        .await;
    if let Some(failed) = spawn_failed(program, &result) {
        return failed;
    }
    let out = result.expect("a spawn that did not fail has an output");
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    let shown = if stdout.is_empty() {
        format!("{program} {tool}: done")
    } else {
        stdout.clone()
    };
    Outcome::Ok {
        surface: Some(ctx.ui.text(shown)),
        value: Some(json!({
            "stdout": stdout,
            "stderr": String::from_utf8_lossy(&out.stderr).trim(),
        })),
    }
}

/// The failure of a spawn, or `None` when it exited 0.
fn spawn_failed(
    program: &str,
    result: &Result<orrery_ext_api::SpawnOutput, BrokerError>,
) -> Option<Outcome> {
    match result {
        Ok(out) if out.status == Some(0) => None,
        Ok(out) => {
            let said = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            let said = if said.is_empty() {
                String::from_utf8_lossy(&out.stdout).trim().to_owned()
            } else {
                said
            };
            let message = if out.timed_out {
                format!("`{program}` timed out")
            } else {
                format!("`{program}` exited with {:?}: {said}", out.status)
            };
            Some(Outcome::Failed {
                code: program.to_owned(),
                message,
            })
        }
        Err(e @ (BrokerError::Denied { .. } | BrokerError::Cancelled { .. })) => {
            Some(e.clone().into_outcome())
        }
        Err(e) => Some(Outcome::Failed {
            code: program.to_owned(),
            message: e.to_string(),
        }),
    }
}

/// What the model is told when gitoxide refused.
fn failed(e: &GitError) -> Outcome {
    let code = match e {
        GitError::NotARepository { .. } => "not_a_repository",
        GitError::NoWorktree { .. } => "no_worktree",
        GitError::NoSuchRevision(_) => "no_such_revision",
        GitError::Failed { .. } => "git",
    };
    Outcome::Failed {
        code: code.to_owned(),
        message: e.to_string(),
    }
}

#[async_trait]
impl NativeExtension for GitTools {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn tools(&self) -> Vec<ToolDef> {
        let repo_field = json!({
            "repo": {
                "type": "string",
                "description": "Path to the repository. Defaults to the workspace root.",
            },
        });
        let with = |extra: Value| -> Value {
            let mut props = repo_field.clone();
            if let (Some(p), Some(e)) = (props.as_object_mut(), extra.as_object()) {
                for (k, v) in e {
                    p.insert(k.clone(), v.clone());
                }
            }
            json!({ "type": "object", "properties": props })
        };
        // Every one of these `requires` `read`: without the list, a missing
        // grant is either a whole failed extension or a surprise at the first
        // call. With it, the ledger says at load time which verbs cannot work.
        let reads = [Aspect::Read];
        let spawns = [Aspect::Spawn];

        vec![
            ToolDef::new("status")
                .described(
                    "What is different between HEAD, the index and the worktree. \
                     One row per path with a state of M, A, D, R or ?.",
                )
                .with_schema(with(json!({})))
                .requiring(reads),
            ToolDef::new("log")
                .described(
                    "Commits behind a revision, newest first: short id, subject, \
                     author and unix time.",
                )
                .with_schema(with(json!({
                    "rev": { "type": "string", "description": "Where to start. Defaults to HEAD." },
                    "limit": {
                        "type": "integer",
                        "description":
                            "How many commits, at most 500. Defaults to 20.",
                        "minimum": 1,
                    },
                })))
                .requiring(reads),
            ToolDef::new("show")
                .described("One commit: who wrote it, what it said, and which paths it touched.")
                .with_schema(with(json!({
                    "rev": { "type": "string", "description": "Which commit. Defaults to HEAD." },
                })))
                .requiring(reads),
            ToolDef::new("diff")
                .described(
                    "Which paths differ between two revisions. With only `to`, \
                     compares it against its own parent.",
                )
                .with_schema(with(json!({
                    "from": { "type": "string", "description": "The older side." },
                    "to": { "type": "string", "description": "The newer side. Defaults to HEAD." },
                })))
                .requiring(reads),
            ToolDef::new("blame")
                .described("Who last touched each line of a file, as of a revision.")
                .with_schema(with(json!({
                    "path": {
                        "type": "string",
                        "description": "The file, relative to the repository root.",
                    },
                    "rev": { "type": "string", "description": "As of when. Defaults to HEAD." },
                })))
                .requiring(reads),
            ToolDef::new("commit")
                .described(
                    "Record changes as a commit. Asks for consent unless \
                     `tool(git.commit)` is allowed. Commits what is staged; \
                     `paths` stages and commits just those files, `all` also \
                     takes every modified tracked file.",
                )
                .with_schema(with(json!({
                    "message": { "type": "string", "description": "The commit message." },
                    "paths": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Only these paths, relative to the repository.",
                    },
                    "all": { "type": "boolean", "description": "Also commit every modified tracked file." },
                })))
                .requiring(spawns),
            ToolDef::new("push")
                .described(
                    "Push commits to a remote. Asks for consent unless \
                     `tool(git.push)` is allowed.",
                )
                .with_schema(with(json!({
                    "remote": { "type": "string", "description": "Defaults to origin when a branch is named." },
                    "branch": { "type": "string", "description": "Defaults to the upstream of the current branch." },
                })))
                .requiring(spawns),
            ToolDef::new("pr")
                .described(
                    "Open a pull request for the current branch with `gh`. Asks \
                     for consent unless `tool(git.pr)` is allowed.",
                )
                .with_schema(with(json!({
                    "title": { "type": "string", "description": "The pull request title." },
                    "body": { "type": "string", "description": "The description. Empty by default." },
                    "base": { "type": "string", "description": "The branch to merge into. Defaults to the repository's default branch." },
                })))
                .requiring(spawns),
        ]
    }

    async fn call(&self, tool: &str, input: Value, ctx: &CallCtx) -> Result<Outcome, HostError> {
        if matches!(tool, "commit" | "push" | "pr") {
            if ctx.is_cancelled() {
                return Ok(Outcome::Cancelled {
                    reason: orrery_proto::CancelReason::User,
                });
            }
            return Ok(write_verb(tool, &input, ctx).await);
        }
        let dir = repo_arg(&input);
        if let Some(denied) = may_read(ctx, &dir).await {
            return Ok(denied);
        }
        // Cancellation between the check and the work is not a hypothetical:
        // `status` on a large tree is the slowest thing in this crate.
        if ctx.is_cancelled() {
            return Ok(Outcome::Cancelled {
                reason: orrery_proto::CancelReason::User,
            });
        }

        let repository = match repo::open(&dir) {
            Ok(r) => r,
            Err(e) => return Ok(failed(&e)),
        };
        let rev = input.get("rev").and_then(Value::as_str);

        Ok(match tool {
            "status" => match repo::status(&repository) {
                Ok(changes) => changes_outcome(ctx, "status", &changes),
                Err(e) => failed(&e),
            },
            "log" => {
                let limit = input
                    .get("limit")
                    .and_then(Value::as_u64)
                    .map_or(DEFAULT_LOG_LIMIT, |n| {
                        usize::try_from(n).unwrap_or(DEFAULT_LOG_LIMIT)
                    })
                    .clamp(1, MAX_LOG_LIMIT);
                match repo::log(&repository, rev, limit) {
                    Ok(entries) => entries_outcome(ctx, &entries),
                    Err(e) => failed(&e),
                }
            }
            "show" => match repo::show(&repository, rev) {
                Ok((entry, changes)) => {
                    let surface = ctx.ui.table(
                        ["path", "state", "from"],
                        changes.iter().map(|c| {
                            vec![
                                c.path.clone(),
                                c.state.clone(),
                                c.old_path.clone().unwrap_or_default(),
                            ]
                        }),
                    );
                    Outcome::Ok {
                        surface: Some(surface),
                        value: Some(json!({
                            "commit": entry_json(&entry),
                            "changes": changes.iter().map(change_json).collect::<Vec<_>>(),
                        })),
                    }
                }
                Err(e) => failed(&e),
            },
            "diff" => {
                let from = input.get("from").and_then(Value::as_str);
                let to = input.get("to").and_then(Value::as_str);
                match repo::diff(&repository, from, to) {
                    Ok(changes) => changes_outcome(ctx, "diff", &changes),
                    Err(e) => failed(&e),
                }
            }
            "blame" => {
                let Some(path) = input.get("path").and_then(Value::as_str) else {
                    return Ok(Outcome::Failed {
                        code: "bad_request".to_owned(),
                        message: "`blame` needs a `path`".to_owned(),
                    });
                };
                match repo::blame(&repository, path, rev) {
                    Ok(lines) => {
                        let surface = ctx.ui.table(
                            ["line", "commit", "author"],
                            lines
                                .iter()
                                .map(|l| vec![l.line.to_string(), l.sha.clone(), l.author.clone()]),
                        );
                        Outcome::Ok {
                            surface: Some(surface),
                            value: Some(json!({
                                "path": path,
                                "lines": lines
                                    .iter()
                                    .map(|l| json!({
                                        "line": l.line,
                                        "commit": l.sha,
                                        "author": l.author,
                                    }))
                                    .collect::<Vec<_>>(),
                            })),
                        }
                    }
                    Err(e) => failed(&e),
                }
            }
            other => {
                return Err(HostError::NoSuchTool {
                    ext: ctx.ext.clone(),
                    tool: other.to_owned(),
                });
            }
        })
    }
}

fn change_json(c: &repo::Change) -> Value {
    let mut v = json!({ "path": c.path, "state": c.state });
    if let (Some(old), Some(map)) = (&c.old_path, v.as_object_mut()) {
        map.insert("old_path".to_owned(), json!(old));
    }
    v
}

fn entry_json(e: &repo::Entry) -> Value {
    json!({ "sha": e.sha, "subject": e.subject, "author": e.author, "time": e.time })
}

/// A table for a person and the same rows as JSON for the model.
///
/// Both, not one: the surface is what a client draws, and `value` is what goes
/// back into the context window. Feeding a rendered table to a model is how a
/// tool result becomes unparseable the first time a path contains a space.
fn changes_outcome(ctx: &CallCtx, what: &str, changes: &[repo::Change]) -> Outcome {
    let surface = if changes.is_empty() {
        ctx.ui.text(format!("{what}: nothing to report"))
    } else {
        ctx.ui.table(
            ["path", "state", "from"],
            changes.iter().map(|c| {
                vec![
                    c.path.clone(),
                    c.state.clone(),
                    c.old_path.clone().unwrap_or_default(),
                ]
            }),
        )
    };
    Outcome::Ok {
        surface: Some(surface),
        value: Some(json!(changes.iter().map(change_json).collect::<Vec<_>>())),
    }
}

fn entries_outcome(ctx: &CallCtx, entries: &[repo::Entry]) -> Outcome {
    let surface = ctx.ui.table(
        ["commit", "subject", "author"],
        entries
            .iter()
            .map(|e| vec![e.sha.clone(), e.subject.clone(), e.author.clone()]),
    );
    Outcome::Ok {
        surface: Some(surface),
        value: Some(json!(entries.iter().map(entry_json).collect::<Vec<_>>())),
    }
}
