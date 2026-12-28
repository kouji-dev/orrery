//! `grep` and `glob` — the two that walk a tree.
//!
//! # Everything goes through the broker, names included
//!
//! Discovery is [`BrokerFacade::list`](orrery_ext_api::BrokerFacade::list) and
//! not `std::fs::read_dir`: a path this call may not read is not **named** in a
//! result either, which is what walking around the broker used to cost. Every
//! byte goes the same way — `grep` reads each candidate through
//! [`BrokerFacade::read`](orrery_ext_api::BrokerFacade::read) under the call's
//! ceiling, so a 10 MB file costs the ceiling and not 10 MB.

use std::path::{Path, PathBuf};

use orrery_ext_api::{CallCtx, ListRequest, ReadRequest};
use orrery_proto::Outcome;
use regex::Regex;
use serde_json::Value;

use crate::lines::{Lines, MAX_LINE};
use crate::path::normalise;
use crate::{bad_input, cancelled, string_arg, text_outcome, whole_arg};

/// How many entries a walk will look at before it stops.
///
/// A walk is a tool call, and a tool call has a ceiling. Without this, a glob
/// over `/` is bounded only by patience.
const MAX_ENTRIES: usize = 20_000;

/// How many matches `grep` reports when nobody says otherwise.
const DEFAULT_MAX_MATCHES: usize = 200;

/// How many paths `glob` reports when nobody says otherwise. A `**` over a
/// real project is thousands of paths: past this, it says how many more
/// there were and to narrow the pattern, rather than filling a context.
const DEFAULT_MAX_PATHS: usize = 200;

/// The most `max_matches` or `max_results` may ask for: the model picks the number, so it gets a ceiling.
const MAX_ASKED: u64 = 1_000;

/// Where to start walking: the `path` argument, or the process's directory.
///
/// Normalised, so a root of `$WORKSPACE/..` is *asked about* as what it
/// actually is rather than as a string a `$WORKSPACE/**` grant happens to
/// match.
fn root(input: &Value) -> PathBuf {
    input
        .get("path")
        .and_then(Value::as_str)
        .map_or_else(|| PathBuf::from("."), normalise)
}

/// A count the model asked for, between 1 and [`MAX_ASKED`].
#[allow(clippy::result_large_err)]
fn asked(input: &Value, name: &str, default: usize) -> Result<usize, Outcome> {
    Ok(whole_arg(input, name, 0)?.map_or(default, |n| n.clamp(1, MAX_ASKED) as usize))
}

/// What a walk found.
struct Walk {
    /// Each file, and its path relative to the walk's root with forward slashes.
    files: Vec<(PathBuf, String)>,
    /// What turns a root-relative path into a workspace-relative one: the root itself when it was given relative.
    prefix: String,
    /// Whether the broker stopped before the end of the tree.
    truncated: bool,
}

impl Walk {
    /// A path as the model will hand it back to `read`.
    fn shown(&self, rel: &str) -> String {
        format!("{}{rel}", self.prefix)
    }
}

/// Every file under `root`, through the broker, capped.
///
/// The `Err` half is the broker's own refusal, already in the shape a client
/// renders: a broker that does not offer discovery, or a root this call may not
/// see, is reported rather than quietly walked around.
#[allow(clippy::result_large_err)]
async fn walk(root: &Path, ctx: &CallCtx) -> Result<Walk, Outcome> {
    let listing = ctx
        .broker
        .list(ListRequest::new(root, MAX_ENTRIES as u64).recursive())
        .await
        .map_err(orrery_ext_api::BrokerError::into_outcome)?;
    // The broker answers in absolute paths; a relative root was resolved against the workspace, to the shallowest entry's parent.
    // shortcut: wrong when every direct child of the root is hidden by the grants; upgrade when a listing names its resolved root.
    let as_asked = listing.entries.iter().all(|e| e.path.starts_with(root));
    let (base, prefix) = if as_asked {
        (root.to_path_buf(), String::new())
    } else {
        let base = listing
            .entries
            .iter()
            .min_by_key(|e| e.path.components().count())
            .and_then(|e| e.path.parent())
            .map_or_else(|| root.to_path_buf(), Path::to_path_buf);
        let prefix = if root == Path::new(".") {
            String::new()
        } else {
            format!("{}/", slashes(root))
        };
        (base, prefix)
    };
    let mut files: Vec<(PathBuf, String)> = listing
        .entries
        .into_iter()
        .filter(|e| !e.is_dir)
        .map(|e| {
            let rel = slashes(e.path.strip_prefix(&base).unwrap_or(e.path.as_path()));
            (e.path, rel)
        })
        .collect();
    files.sort();
    Ok(Walk {
        files,
        prefix,
        truncated: listing.truncated,
    })
}

/// The line that tells the model a walk did not reach the whole tree.
fn cut_short(what: &str) -> String {
    format!(
        "\n[the walk stopped after {MAX_ENTRIES} entries, so some files were not {what}: narrow `path`]"
    )
}

/// Search one file to its end, in pieces: the matching lines, and what to say
/// after them. `refused` is why it could not be listed, and the answer when it
/// cannot be read as a file either.
async fn grep_file(
    file: &Path,
    shown: &str,
    matcher: &Regex,
    max: usize,
    refused: Outcome,
    ctx: &CallCtx,
) -> Result<(Vec<String>, String), Outcome> {
    let mut file = match Lines::open(ctx, file).await {
        Ok(file) => file,
        Err(stopped @ Outcome::Cancelled { .. }) => return Err(stopped),
        // Both reasons: why it is no folder, and why it is no file either.
        Err(unread) => {
            return Err(match (refused, unread) {
                (
                    Outcome::Failed { code, message },
                    Outcome::Failed {
                        message: unread, ..
                    },
                ) => Outcome::Failed {
                    code,
                    message: format!("{message}\n{unread}"),
                },
                (refused, _) => refused,
            });
        }
    };
    if file.binary {
        return Err(bad_input(format!(
            "`{shown}` is not text, so there are no lines to search"
        )));
    }
    let mut lines: Vec<String> = Vec::new();
    let mut held = 0;
    let mut long = 0;
    let mut notes = String::new();
    while lines.len() < max {
        let Some(line) = file.next().await? else {
            break;
        };
        if held >= ctx.budget.output_bytes {
            notes.push_str(&format!(
                "\n[stopped after {held} bytes of matching lines: narrow the pattern]"
            ));
            break;
        }
        long += u64::from(line.cut);
        let text = String::from_utf8_lossy(&line.bytes);
        let text = text.lines().next().unwrap_or_default();
        if matcher.is_match(text) {
            let hit = format!("{shown}:{}: {}", line.number, text.trim_end());
            held += hit.len() as u64;
            lines.push(hit);
        }
    }
    if long > 0 {
        notes.push_str(&format!(
            "\n[{long} line(s) are longer than {MAX_LINE} bytes: only the start of each was searched]"
        ));
    }
    if let Some(why) = file.cut_short() {
        notes.push_str(&format!("\n[{why}]"));
    }
    Ok((lines, notes))
}

/// Search a tree, bounded per file, or one file whole.
pub(crate) async fn grep(input: Value, ctx: &CallCtx) -> Result<Outcome, Outcome> {
    let pattern = string_arg(&input, "pattern")?;
    let root = root(&input);
    let max = asked(&input, "max_matches", DEFAULT_MAX_MATCHES)?;
    // A pattern that is not a regex is still worth looking for, as the literal text it is.
    let (matcher, literal) = match Regex::new(&pattern) {
        Ok(re) => (re, false),
        Err(_) => (
            Regex::new(&regex::escape(&pattern)).map_err(|e| {
                bad_input(format!(
                    "`pattern` is too long to search for; shorten it: {e}"
                ))
            })?,
            true,
        ),
    };

    let walked = match walk(&root, ctx).await {
        Ok(walked) => walked,
        Err(stopped @ Outcome::Cancelled { .. }) => return Err(stopped),
        Err(refused) => {
            let shown = input.get("path").and_then(Value::as_str).unwrap_or(".");
            let (lines, notes) = grep_file(&root, shown, &matcher, max, refused, ctx).await?;
            let report = grep_report(&pattern, literal, &lines, max) + &notes;
            return Ok(text_outcome(ctx, report));
        }
    };
    let mut lines: Vec<String> = Vec::new();
    let mut truncated_files: Vec<String> = Vec::new();
    for (file, rel) in &walked.files {
        if lines.len() >= max {
            break;
        }
        // The one tool that loops. A cancel that arrives after the walk has to
        // be noticed between files, or a cancelled turn keeps reading up to
        // `MAX_ENTRIES` of them.
        if ctx.is_cancelled() {
            return Ok(cancelled());
        }
        let Ok(chunk) = ctx
            .broker
            .read(ReadRequest::new(file, ctx.budget.output_bytes))
            .await
        else {
            // A file this call may not read is a file this call does not
            // search. The denial is already in the audit.
            continue;
        };
        // A binary file has no lines to report, and its bytes cost far more
        // tokens than they say (a session database, for one).
        if chunk.bytes.contains(&0) {
            continue;
        }
        let shown = walked.shown(rel);
        if !chunk.eof {
            truncated_files.push(shown.clone());
        }
        let text = String::from_utf8_lossy(&chunk.bytes);
        for (n, line) in text.lines().enumerate() {
            if matcher.is_match(line) {
                lines.push(format!("{shown}:{}: {}", n + 1, line.trim_end()));
                if lines.len() >= max {
                    break;
                }
            }
        }
    }

    let mut report = grep_report(&pattern, literal, &lines, max);
    if !truncated_files.is_empty() {
        report.push_str(&format!(
            "\n[only the first {} bytes of {} file(s) were searched: {}]",
            ctx.budget.output_bytes,
            truncated_files.len(),
            truncated_files.join(", ")
        ));
    }
    if walked.truncated {
        report.push_str(&cut_short("searched"));
    }
    Ok(text_outcome(ctx, report))
}

/// What `grep` says: the matching lines, then what the pattern and the count did.
fn grep_report(pattern: &str, literal: bool, lines: &[String], max: usize) -> String {
    let mut report = if lines.is_empty() {
        format!("no match for `{pattern}`")
    } else {
        lines.join("\n")
    };
    if literal {
        report.push_str(&format!(
            "\n[`{pattern}` is not a valid regex, so it was searched as literal text]"
        ));
    }
    if lines.len() >= max {
        report.push_str(&format!(
            "\n[stopped at {max} matches: narrow the pattern or `path`, or raise max_matches (at most {MAX_ASKED})]"
        ));
    }
    report
}

/// List the files matching a glob.
pub(crate) async fn glob(input: Value, ctx: &CallCtx) -> Result<Outcome, Outcome> {
    let pattern = string_arg(&input, "pattern")?;
    let root = root(&input);
    let matcher = globset::Glob::new(&pattern)
        .map_err(|e| bad_input(format!("`{pattern}` is not a glob: {e}")))?
        .compile_matcher();

    let max = asked(&input, "max_results", DEFAULT_MAX_PATHS)?;
    let walked = walk(&root, ctx).await?;
    let hits: Vec<String> = walked
        .files
        .iter()
        .filter(|(_, rel)| matcher.is_match(rel))
        .map(|(_, rel)| walked.shown(rel))
        .collect();

    let mut report = glob_report(&pattern, &hits, max);
    if walked.truncated {
        report.push_str(&cut_short("listed"));
    }
    Ok(text_outcome(ctx, report))
}

/// What `glob` says: the first `max` paths, then how many more there were.
fn glob_report(pattern: &str, hits: &[String], max: usize) -> String {
    if hits.is_empty() {
        return format!("nothing matches `{pattern}`");
    }
    let mut report = hits
        .iter()
        .take(max)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    if hits.len() > max {
        report.push_str(&format!(
            "\n[{} more not shown: narrow the pattern, or raise max_results (at most {MAX_ASKED})]",
            hits.len() - max
        ));
    }
    report
}

/// A path with forward slashes, so a glob means the same thing on every platform.
fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::glob_report;

    #[test]
    fn glob_says_how_many_more_rather_than_listing_them_all() {
        let hits: Vec<String> = (0..450).map(|i| format!("f{i:03}.rs")).collect();
        let report = glob_report("**", &hits, 200);
        assert_eq!(
            report.lines().count(),
            201,
            "200 paths and one line saying the rest"
        );
        assert!(
            report.ends_with(
                "[250 more not shown: narrow the pattern, or raise max_results (at most 1000)]"
            ),
            "{report}"
        );
        assert_eq!(
            glob_report("*.rs", &hits[..3], 200).lines().count(),
            3,
            "under the cap, all of them"
        );
        assert_eq!(glob_report("*.md", &[], 200), "nothing matches `*.md`");
    }
}
