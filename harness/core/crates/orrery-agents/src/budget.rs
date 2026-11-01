//! A sub-agent's cap (decision 0029 §2–§3).
//!
//! The main agent has no cap unless one is set; a sub-agent always has one.
//! Each field resolves on its own, the most specific level first:
//!
//! 1. the spawn call (`spawn_agents` / `agents.spawn` arguments);
//! 2. the brief — a closing `budget:` line its writer may add;
//! 3. the creating extension's config (`[extensions.<id>] maxTurns`,
//!    `maxUsd`);
//! 4. core's default: [`DEFAULT_TURNS`] turns, no cost cap.
//!
//! Then it narrows: never above a capped parent's turns, never more money
//! than a capped parent has left to share (decision 0011 §1).
//!
//! Every sub-agent's system prompt ends with [`EXIT_SECTION`], after
//! whatever its extension gave, so it knows when to stop and how to report.

use orrery_ext_api::offer::{SpawnCap, usd_to_micro};

/// A sub-agent's turns when no level sets them.
pub const DEFAULT_TURNS: u32 = 16;

/// Core's closing section of every sub-agent's system prompt (decision 0029
/// §3). Appended after the extension's prompt; an extension cannot remove it.
pub const EXIT_SECTION: &str = "## When to stop\n\
Finish as soon as the task is done, or as soon as you find it cannot be done. \
Then report and stop: call `agent_done` with your answer, or `agent_fail` saying why it cannot be done. \
Either way, say what you found so far. Your turns are limited: report before they run out.";

/// `prompt` with core's exit section after it.
#[must_use]
pub fn with_exit_section(prompt: Option<&str>) -> String {
    match prompt.map(str::trim_end).filter(|p| !p.is_empty()) {
        Some(p) => format!("{p}\n\n{EXIT_SECTION}"),
        None => EXIT_SECTION.to_owned(),
    }
}

/// Which level set a cap, for the stop that names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// The spawn call's arguments.
    Call,
    /// The brief's `budget:` line.
    Brief,
    /// The creating extension's config.
    Config,
    /// Core's default.
    Default,
    /// Narrowed to what a capped parent had.
    Parent,
}

impl Level {
    /// In words: `16 turns (sub-agent default)`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Call => "set by the spawn call",
            Self::Brief => "set by the brief",
            Self::Config => "set by the extension's config",
            Self::Default => "sub-agent default",
            Self::Parent => "the parent's remaining budget",
        }
    }
}

/// A sub-agent's resolved cap, and where each part came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cap {
    /// Turns; always set for a sub-agent.
    pub max_turns: u32,
    /// Where the turns came from.
    pub turns_from: Level,
    /// Money in micro-USD, when any level set it.
    pub max_micro_usd: Option<u64>,
    /// Where the money came from.
    pub usd_from: Option<Level>,
}

impl Cap {
    /// `16 turns (sub-agent default) · $0.50 (set by the brief)`.
    #[must_use]
    pub fn describe(&self) -> String {
        let mut out = format!("{} turns ({})", self.max_turns, self.turns_from.as_str());
        if let (Some(m), Some(from)) = (self.max_micro_usd, self.usd_from) {
            out.push_str(&format!(
                " · ${:.2} ({})",
                m as f64 / 1_000_000.0,
                from.as_str()
            ));
        }
        out
    }
}

/// Resolve each field, most specific level first (decision 0029 §2).
#[must_use]
pub fn resolve(call: SpawnCap, brief: SpawnCap, config: SpawnCap) -> Cap {
    let pick =
        |levels: [(Option<u64>, Level); 3]| levels.into_iter().find_map(|(v, l)| v.map(|v| (v, l)));
    let turns = pick([
        (
            call.max_turns.filter(|t| *t > 0).map(u64::from),
            Level::Call,
        ),
        (
            brief.max_turns.filter(|t| *t > 0).map(u64::from),
            Level::Brief,
        ),
        (
            config.max_turns.filter(|t| *t > 0).map(u64::from),
            Level::Config,
        ),
    ]);
    let usd = pick([
        (call.max_micro_usd, Level::Call),
        (brief.max_micro_usd, Level::Brief),
        (config.max_micro_usd, Level::Config),
    ]);
    let (max_turns, turns_from) = turns.map_or((DEFAULT_TURNS, Level::Default), |(t, l)| {
        (u32::try_from(t).unwrap_or(u32::MAX), l)
    });
    Cap {
        max_turns,
        turns_from,
        max_micro_usd: usd.map(|(m, _)| m),
        usd_from: usd.map(|(_, l)| l),
    }
}

/// Narrow `cap` under a parent: its turns never above a capped parent's, its
/// money never above what a capped parent has left (`None`: the parent has
/// no cost cap).
///
/// # Errors
///
/// The parent has a cost cap and nothing of it left: `(asked, 0)`.
pub fn narrow(
    mut cap: Cap,
    parent_turns: u32,
    parent_usd_left: Option<u64>,
) -> Result<Cap, (u64, u64)> {
    if parent_turns > 0 && cap.max_turns > parent_turns {
        cap.max_turns = parent_turns;
        cap.turns_from = Level::Parent;
    }
    if let Some(left) = parent_usd_left {
        if left == 0 {
            return Err((cap.max_micro_usd.unwrap_or(1).max(1), 0));
        }
        if cap.max_micro_usd.is_none_or(|m| m > left) {
            cap.max_micro_usd = Some(left);
            cap.usd_from = Some(Level::Parent);
        }
    }
    Ok(cap)
}

/// A brief's closing `budget:` line (decision 0029 §2), parsed and stripped:
/// `budget: max_turns=8, max_usd=0.50`. Either part may be left out; a brief
/// without the line is returned whole with no cap.
#[must_use]
pub fn split_brief(brief: &str) -> (String, SpawnCap) {
    let lines: Vec<&str> = brief.trim_end().lines().collect();
    let Some(last) = lines.iter().rposition(|l| !l.trim().is_empty()) else {
        return (brief.to_owned(), SpawnCap::default());
    };
    let Some(cap) = budget_line(lines[last]) else {
        return (brief.to_owned(), SpawnCap::default());
    };
    let kept = lines[..last].join("\n").trim_end().to_owned();
    (kept, cap)
}

fn budget_line(line: &str) -> Option<SpawnCap> {
    let line = line
        .trim()
        .trim_start_matches(['-', '*', '`', '_', ' '])
        .trim_end_matches(['`', '*', '_']);
    let (head, rest) = line.split_once(':')?;
    if !head.trim().eq_ignore_ascii_case("budget") {
        return None;
    }
    let mut cap = SpawnCap::default();
    let tokens: Vec<&str> = rest
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '=' | ':'))
        .map(|t| t.trim_matches(['*', '`', '_']))
        .filter(|t| !t.is_empty())
        .collect();
    for pair in tokens.windows(2) {
        let (key, value) = (pair[0], pair[1].trim_start_matches('$'));
        match key.to_ascii_lowercase().as_str() {
            "max_turns" | "maxturns" | "turns" => {
                cap.max_turns = value.parse().ok().filter(|t| *t > 0)
            }
            "max_usd" | "maxusd" | "usd" => {
                cap.max_micro_usd = value.parse().ok().and_then(usd_to_micro)
            }
            _ => {}
        }
    }
    Some(cap)
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn cap(t: Option<u32>, usd: Option<u64>) -> SpawnCap {
        SpawnCap {
            max_turns: t,
            max_micro_usd: usd,
        }
    }

    #[test]
    fn the_most_specific_level_wins_each_field() {
        let none = SpawnCap::default();
        let c = resolve(none, none, none);
        assert_eq!(
            (c.max_turns, c.turns_from, c.max_micro_usd),
            (16, Level::Default, None)
        );
        assert_eq!(c.describe(), "16 turns (sub-agent default)");

        let c = resolve(none, none, cap(Some(10), Some(2_000_000)));
        assert_eq!((c.max_turns, c.turns_from), (10, Level::Config));
        assert_eq!(
            (c.max_micro_usd, c.usd_from),
            (Some(2_000_000), Some(Level::Config))
        );

        let c = resolve(none, cap(Some(6), None), cap(Some(10), Some(2_000_000)));
        assert_eq!((c.max_turns, c.turns_from), (6, Level::Brief));
        assert_eq!(
            c.usd_from,
            Some(Level::Config),
            "each field resolves on its own"
        );

        let c = resolve(
            cap(Some(3), Some(500_000)),
            cap(Some(6), None),
            cap(Some(10), None),
        );
        assert_eq!((c.max_turns, c.turns_from), (3, Level::Call));
        assert_eq!(
            (c.max_micro_usd, c.usd_from),
            (Some(500_000), Some(Level::Call))
        );
        assert_eq!(
            c.describe(),
            "3 turns (set by the spawn call) · $0.50 (set by the spawn call)"
        );
    }

    #[test]
    fn a_capped_parent_narrows_and_an_uncapped_one_does_not() {
        let c = resolve(
            cap(Some(40), Some(5_000_000)),
            SpawnCap::default(),
            SpawnCap::default(),
        );
        assert_eq!(narrow(c, 0, None).unwrap(), c, "main has no cap by default");
        let n = narrow(c, 8, Some(1_000_000)).unwrap();
        assert_eq!((n.max_turns, n.turns_from), (8, Level::Parent));
        assert_eq!(
            (n.max_micro_usd, n.usd_from),
            (Some(1_000_000), Some(Level::Parent))
        );
        let free = resolve(
            SpawnCap::default(),
            SpawnCap::default(),
            SpawnCap::default(),
        );
        assert_eq!(
            narrow(free, 0, Some(300)).unwrap().max_micro_usd,
            Some(300),
            "no ask: what is left"
        );
        assert_eq!(
            narrow(free, 0, Some(0)),
            Err((1, 0)),
            "nothing left: refused"
        );
    }

    #[test]
    fn a_briefs_budget_line_is_parsed_and_stripped() {
        let (brief, c) = split_brief(
            "Find the folders.\nReport the top 3.\n\nbudget: max_turns=8, max_usd=0.50\n",
        );
        assert_eq!(brief, "Find the folders.\nReport the top 3.");
        assert_eq!(c, cap(Some(8), Some(500_000)));
        let (_, c) = split_brief("x\n- **Budget:** max_turns: 4");
        assert_eq!(c, cap(Some(4), None));
        let (brief, c) = split_brief("x\nthe budget: is tight");
        assert_eq!(
            (brief.as_str(), c),
            ("x\nthe budget: is tight", SpawnCap::default()),
            "only a budget line"
        );
        let (brief, c) = split_brief("budget in prose\nno line");
        assert_eq!(
            (brief.as_str(), c),
            ("budget in prose\nno line", SpawnCap::default())
        );
    }

    #[test]
    fn the_exit_section_always_comes_last() {
        assert_eq!(with_exit_section(None), EXIT_SECTION);
        let p = with_exit_section(Some("You review code.\n"));
        assert!(p.starts_with("You review code.\n\n## When to stop"), "{p}");
        assert!(
            p.contains("agent_done") && p.contains("agent_fail") && p.contains("found so far"),
            "{p}"
        );
    }
}
