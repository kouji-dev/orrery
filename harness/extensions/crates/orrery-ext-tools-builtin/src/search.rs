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
use serde_json::Value;

use crate::path::normalise;
use crate::{bad_input, cancelled, string_arg, text_outcome};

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

/// Every file under `root`, through the broker, capped.
///
/// The `Err` half is the broker's own refusal, already in the shape a client
/// renders: a broker that does not offer discovery, or a root this call may not
/// see, is reported rather than quietly walked around.
#[allow(clippy::result_large_err)]
async fn walk(root: &Path, ctx: &CallCtx) -> Result<Vec<PathBuf>, Outcome> {
    let listing = ctx
        .broker
        .list(ListRequest::new(root, MAX_ENTRIES as u64).recursive())
        .await
        .map_err(orrery_ext_api::BrokerError::into_outcome)?;
    let mut out: Vec<PathBuf> = listing
        .entries
        .into_iter()
        .filter(|e| !e.is_dir)
        .map(|e| e.path)
        .collect();
    out.sort();
    Ok(out)
}

/// Search a tree, bounded per file.
pub(crate) async fn grep(input: Value, ctx: &CallCtx) -> Result<Outcome, Outcome> {
    let pattern = string_arg(&input, "pattern")?;
    let root = root(&input);
    let max = input
        .get("max_matches")
        .and_then(Value::as_u64)
        .map_or(DEFAULT_MAX_MATCHES, |n| n as usize);

    let mut lines: Vec<String> = Vec::new();
    let mut truncated_files: Vec<String> = Vec::new();
    for file in walk(&root, ctx).await? {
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
            .read(ReadRequest::new(&file, ctx.budget.output_bytes))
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
        if !chunk.eof {
            truncated_files.push(display(&file, &root));
        }
        let text = String::from_utf8_lossy(&chunk.bytes);
        for (n, line) in text.lines().enumerate() {
            if line.contains(&pattern) {
                lines.push(format!(
                    "{}:{}: {}",
                    display(&file, &root),
                    n + 1,
                    line.trim_end()
                ));
                if lines.len() >= max {
                    break;
                }
            }
        }
    }

    let mut report = if lines.is_empty() {
        format!("no match for `{pattern}`")
    } else {
        lines.join("\n")
    };
    if !truncated_files.is_empty() {
        report.push_str(&format!(
            "\n[only the first {} bytes of {} file(s) were searched: {}]",
            ctx.budget.output_bytes,
            truncated_files.len(),
            truncated_files.join(", ")
        ));
    }
    Ok(text_outcome(ctx, report))
}

/// List the files matching a glob.
pub(crate) async fn glob(input: Value, ctx: &CallCtx) -> Result<Outcome, Outcome> {
    let pattern = string_arg(&input, "pattern")?;
    let root = root(&input);
    let matcher = globset::Glob::new(&pattern)
        .map_err(|e| bad_input(format!("`{pattern}` is not a glob: {e}")))?
        .compile_matcher();

    let max = input
        .get("max_results")
        .and_then(Value::as_u64)
        .map_or(DEFAULT_MAX_PATHS, |n| n as usize);
    let mut hits: Vec<String> = walk(&root, ctx)
        .await?
        .into_iter()
        .map(|p| display(&p, &root))
        .filter(|rel| matcher.is_match(rel))
        .collect();
    hits.sort();

    Ok(text_outcome(ctx, glob_report(&pattern, &hits, max)))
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
            "\n[{} more not shown: narrow the pattern, or raise max_results]",
            hits.len() - max
        ));
    }
    report
}

/// A path as the caller will recognise it: relative to the root it asked
/// about, with forward slashes so a glob means the same thing on every
/// platform.
fn display(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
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
            report.ends_with("[250 more not shown: narrow the pattern, or raise max_results]"),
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
