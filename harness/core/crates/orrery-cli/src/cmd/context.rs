//! `orrery context [session]` and `orrery session compact <id>`: what `/context`
//! and `/compact` do, for a script (decisions 0115 §7, 0120 §2).

use orrery_kernel::{CompactAnswer, ContextReport};

use crate::args::Cli;
use crate::cmd::layers;
use crate::exit::{Exit, fail, fail_with};
use crate::style;

/// One part of the grid: its label, its letter in mono, its class in colour.
const PARTS: [(&str, &str, &str); 7] = [
    ("base", "b", "ac"),
    ("instructions", "i", "ok"),
    ("tools", "t", "at"),
    ("skill index", "s", "lv"),
    ("loaded", "l", "ch"),
    ("results", "r", "d"),
    ("messages", "m", "i"),
];

/// A report's tokens by part, in the board's order, then what is free.
#[must_use]
pub(crate) fn parts(report: &ContextReport) -> Vec<(&'static str, u64)> {
    let of = |names: &[&str]| -> u64 {
        report
            .top
            .iter()
            .filter(|(name, _)| names.contains(&name.as_str()))
            .map(|(_, tokens)| *tokens)
            .sum()
    };
    let named = [
        "base",
        "append",
        "environment",
        "agent",
        "spawned",
        "focus",
        "instructions",
        "skills",
        "tool-groups",
    ];
    let other: u64 = report
        .top
        .iter()
        .filter(|(name, _)| !named.contains(&name.as_str()))
        .map(|(_, tokens)| *tokens)
        .sum();
    let values = [
        (
            "base",
            of(&["base", "append", "environment", "agent", "spawned", "focus"]) + other,
        ),
        ("instructions", of(&["instructions"])),
        ("tools", report.tools + of(&["tool-groups"])),
        ("skill index", of(&["skills"])),
        ("loaded", report.loaded_tokens),
        ("results", report.tool_results),
        ("messages", report.conversation),
    ];
    let mut out: Vec<(&'static str, u64)> = values.to_vec();
    out.push(("free", report.window.saturating_sub(report.used())));
    out
}

/// `/context`, as the `context` element takes it.
#[must_use]
pub(crate) fn element(
    report: &ContextReport,
    model: &str,
    resolved: &orrery_config::ResolvedConfig,
) -> serde_json::Value {
    let tokens_k = |t: u64| t as f64 / 1_000.0;
    let shown: Vec<serde_json::Value> = parts(report)
        .into_iter()
        .map(|(label, tokens)| {
            let (letter, class) = PARTS
                .iter()
                .find(|(l, _, _)| *l == label)
                .map_or(("·", "dd"), |(_, letter, class)| (*letter, *class));
            serde_json::json!({ "label": label, "letter": letter, "class": class, "k": tokens_k(tokens) })
        })
        .collect();
    let used = report.used();
    let share = (used * 100).checked_div(report.window).unwrap_or(0);
    let limit_k = tokens_k(report.window);
    serde_json::json!({
        "title": format!("{model} · {share}% of {limit_k:.0}k"),
        "parts": shown,
        "total": format!("{:.1}k / {limit_k:.0}k", tokens_k(used)),
        "limit_k": limit_k,
        "details": details(report, resolved),
    })
}

/// What the grid cannot say: what is loaded, what was cleared, who answers the
/// top and when the next compaction comes.
fn details(
    report: &ContextReport,
    resolved: &orrery_config::ResolvedConfig,
) -> Vec<serde_json::Value> {
    let line = |label: &str, text: String| serde_json::json!({ "label": label, "text": text });
    let mut out = Vec::new();
    if let Some(text) = &report.instructions {
        out.push(line(
            "instructions",
            instruction_files(text, &resolved.root),
        ));
    }
    if !report.loaded.is_empty() {
        out.push(line("loaded", report.loaded.join(" · ")));
    }
    if report.cleared > 0 {
        out.push(line(
            "cleared",
            format!(
                "{} results · {} tokens freed",
                report.cleared, report.cleared_tokens
            ),
        ));
    }
    let builder = resolved.values.str("context");
    let top = match (builder, report.top_reason) {
        (Some(name), Some(reason)) => format!(
            "{name} · changed {} times · last asked at {}",
            report.top_changes,
            reason.name()
        ),
        (None, Some(orrery_kernel::TopReason::Start) | None) => {
            "Orrery's · unchanged since the start".to_owned()
        }
        (None, Some(reason)) => format!("Orrery's · last rebuilt at {}", reason.name()),
        (Some(name), None) => name.to_owned(),
    };
    out.push(line("top", top));
    if let Some(focus) = &report.focus {
        out.push(line("focus", focus.clone()));
    }
    let who = resolved
        .values
        .str("compactor")
        .map_or_else(|| "by Orrery".to_owned(), str::to_owned);
    out.push(line(
        "compaction",
        format!(
            "at {:.0}% · {who} · {} so far · /compact compacts now",
            report.compaction_at * 100.0,
            report.compactions
        ),
    ));
    out
}

/// Which files the `instructions` section holds, nearest the root's names, and
/// which were cut: its own lines say.
fn instruction_files(text: &str, root: &std::path::Path) -> String {
    let short = |path: &str| {
        let path = path.trim();
        std::path::Path::new(path)
            .strip_prefix(root)
            .map_or_else(|_| path.to_owned(), |p| p.display().to_string())
    };
    let mut kept = Vec::new();
    let mut cut = Vec::new();
    for l in text.lines() {
        if let Some(path) = l
            .strip_prefix("Instructions from ")
            .and_then(|l| l.strip_suffix(':'))
        {
            kept.push(short(path));
        } else if let Some(rest) = l.strip_prefix("[left out: ") {
            cut.push(short(rest.split(" does not fit").next().unwrap_or(rest)));
        } else if let Some(rest) = l.strip_prefix("[cut: ") {
            cut.push(short(rest.split(" is longer than").next().unwrap_or(rest)));
        }
    }
    let mut out = kept.join(" · ");
    if !cut.is_empty() {
        out.push_str(&format!(" · cut: {}, over the share", cut.join(", ")));
    }
    out
}

/// Print a report: JSON for a script, a table for a person.
fn print(cli: &Cli, report: &ContextReport, session: &str) {
    if layers::wants_json(cli) {
        println!(
            "{}",
            serde_json::json!({ "session": session, "report": report, "parts": parts(report) })
        );
        return;
    }
    println!(
        "{} {}",
        style::strong("Context"),
        style::quiet(&format!(
            "{session} · {} of {}",
            report.used(),
            report.window
        ))
    );
    for (label, tokens) in parts(report) {
        println!("  {label:<13} {tokens:>8}");
    }
    if !report.loaded.is_empty() {
        println!("  loaded: {}", report.loaded.join(", "));
    }
    if report.cleared > 0 {
        println!(
            "  cleared: {} results, {} tokens",
            report.cleared, report.cleared_tokens
        );
    }
    if let Some(reason) = report.top_reason {
        println!(
            "  top: last changed for {}, {} times",
            reason.name(),
            report.top_changes
        );
    }
    if report.compactions > 0 {
        println!("  compactions: {}", report.compactions);
    }
    if let Some(focus) = &report.focus {
        println!("  focus: {focus}");
    }
}

/// `orrery context [session]`: the session's own rows, with no model called.
pub fn dispatch(cli: &Cli, session: Option<&str>) -> ! {
    let (built, harness_id) = open(cli, session);
    let rt = built.handle();
    let report = rt
        .block_on(built.context_report())
        .unwrap_or_else(|e| fail(Exit::Kernel, e));
    print(cli, &report, &harness_id);
    Exit::Ok.exit()
}

/// `orrery session compact <id> [--keep N] [--prompt <text>]`.
pub fn compact(cli: &Cli, id: &str, keep: Option<u32>, prompt: Option<String>) -> ! {
    let (built, session) = open(cli, Some(id));
    let answer = built
        .handle()
        .block_on(built.compact(
            keep,
            prompt,
            orrery_kernel::CompactBy::Person,
            tokio_util::sync::CancellationToken::new(),
        ))
        .unwrap_or_else(|e| fail(Exit::Kernel, e));
    if layers::wants_json(cli) {
        println!(
            "{}",
            match &answer {
                CompactAnswer::Done {
                    turns,
                    before,
                    after,
                } => serde_json::json!({
                    "session": session, "compacted": true,
                    "turns": turns, "before": before, "after": after,
                }),
                CompactAnswer::Nothing =>
                    serde_json::json!({ "session": session, "compacted": false, "why": "nothing to compact" }),
                CompactAnswer::Unavailable =>
                    serde_json::json!({ "session": session, "compacted": false, "why": "no compactor" }),
                CompactAnswer::Failed { why } =>
                    serde_json::json!({ "session": session, "compacted": false, "why": why }),
                other =>
                    serde_json::json!({ "session": session, "compacted": false, "why": format!("{other:?}") }),
            }
        );
    }
    match answer {
        CompactAnswer::Done {
            turns,
            before,
            after,
        } => {
            if !layers::wants_json(cli) {
                eprintln!(
                    "{} {turns} turns · {before} → {after} tokens",
                    style::good("compacted:")
                );
            }
            Exit::Ok.exit()
        }
        CompactAnswer::Nothing => {
            if !layers::wants_json(cli) {
                eprintln!("{} nothing to compact yet", style::quiet("orrery:"));
            }
            Exit::Ok.exit()
        }
        CompactAnswer::Unavailable => fail_with(
            Exit::Usage,
            &style::Report::failure("there is no compactor without a model").step(
                "name one",
                "orrery --provider <id>:<model> session compact <id>",
            ),
        ),
        CompactAnswer::Failed { why } => fail_with(
            Exit::Kernel,
            &style::Report::failure("the compaction failed, and the history is as it was")
                .note(why)
                .step(
                    "try again, or name another",
                    "compactor = \"<name>\" in config.toml",
                ),
        ),
        other => fail(Exit::Kernel, format!("{other:?}")),
    }
}

/// A session opened on `id`, or the latest, with the provider the layers name.
fn open(cli: &Cli, id: Option<&str>) -> (std::sync::Arc<orrery_harness::Harness>, String) {
    let mut setup = crate::cmd::setup(cli);
    setup.session = match id {
        Some(id) => orrery_harness::resume::SessionChoice::Resume(id.to_owned()),
        None => orrery_harness::resume::SessionChoice::Continue,
    };
    let harness = crate::cmd::session_from(&setup).harness();
    let shown = harness.session().to_string();
    (harness, shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> ContextReport {
        let mut top = std::collections::BTreeMap::new();
        top.insert("base".to_owned(), 100);
        top.insert("environment".to_owned(), 20);
        top.insert("instructions".to_owned(), 300);
        top.insert("skills".to_owned(), 50);
        top.insert("tool-groups".to_owned(), 10);
        ContextReport {
            window: 2_000,
            top,
            tools: 200,
            conversation: 400,
            tool_results: 500,
            ..ContextReport::default()
        }
    }

    #[test]
    fn the_parts_add_up_to_the_window() {
        let parts = parts(&report());
        let sum: u64 = parts.iter().map(|(_, t)| t).sum();
        assert_eq!(sum, 2_000);
        let of = |n: &str| parts.iter().find(|(l, _)| *l == n).unwrap().1;
        assert_eq!(of("base"), 120, "with the environment");
        assert_eq!(of("tools"), 210, "with the group lines");
        assert_eq!(of("skill index"), 50);
        assert_eq!(of("results"), 500);
        assert_eq!(of("free"), 2_000 - 1_580);
    }

    #[test]
    fn the_files_in_the_top_are_named_and_a_cut_says_so() {
        let root = std::path::Path::new("/repo");
        let text = "Instructions from /repo/AGENTS.md:
rules

[left out: /repo/docs/AGENTS.md does not fit `instructions.share`. Read it.]";
        let said = instruction_files(text, root);
        assert!(said.starts_with("AGENTS.md"), "{said}");
        assert!(said.contains("cut:"), "{said}");
        assert!(said.contains("AGENTS.md, over the share"), "{said}");
    }

    #[test]
    fn a_full_window_has_nothing_free() {
        let mut full = report();
        full.conversation = 9_000;
        assert_eq!(parts(&full).last().unwrap().1, 0);
    }
}
