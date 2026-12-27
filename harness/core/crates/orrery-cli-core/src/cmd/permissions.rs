//! `orrery permissions explain` - why a call would be allowed or denied.
//!
//! The answer comes from [`PolicyEngine::explain`], which is the same engine a
//! session checks against: the CLI parses a call, hands it over and prints what
//! comes back. Nothing about the verdict is computed here, because an
//! explanation a client works out for itself is an explanation that can
//! disagree with the decision.
//!
//! Implementation plan: `harness/docs/plans/07-policy-broker-audit.md` task 10,
//! surfaced by `harness/docs/plans/17-cli.md` task 6.

use orrery_policy::{Explanation, PendingCall, PolicyEngine, RuleMatch, Verdict};
use orrery_proto::{Aspect, Subject};

use crate::args::{Cli, PermissionsCommand};
use crate::cmd::layers;
use crate::exit::{Exit, fail, fail_with};
use crate::style;

/// Dispatch a `permissions` subcommand.
pub fn dispatch(cli: &Cli, command: &PermissionsCommand) -> ! {
    let PermissionsCommand::Explain { call, subject } = command;
    let pending = parse_call(call).unwrap_or_else(|e| fail_with(Exit::Usage, &not_a_call(&e)));
    let subject = parse_subject(subject.as_deref()).unwrap_or_else(|e| fail(Exit::Usage, e));

    let resolved = layers::resolve(cli);
    // `layers::rules` is what a run is built from too — a profile folds its
    // shorthands in on both sides — so this explanation is of the rule set that
    // will actually decide, not of a second one that resembles it.
    let engine = PolicyEngine::new(layers::rules(cli, &resolved));
    let pending =
        in_its_folder(pending, engine.rules().root()).unwrap_or_else(|e| fail(Exit::Usage, e));

    let explanation = engine.explain(&pending, &subject);
    if layers::wants_json(cli) {
        println!("{}", json(&explanation));
    } else {
        print!("{explanation}");
    }
    Exit::Ok.exit()
}

/// Who is asking. `agent` when nobody said.
///
/// The answer for `agent:planner` is not the answer for `agent`: a sub-agent
/// inherits the agent's rules and its own file narrows them. That the command
/// could only ever ask about `agent` is why `explain` and `check` could
/// disagree about sub-agents for as long as they did.
fn parse_subject(text: Option<&str>) -> Result<Subject, String> {
    let Some(text) = text else {
        return Ok(Subject::Agent);
    };
    text.trim().parse::<Subject>().map_err(|e| e.to_string())
}

/// What a call looks like, one example per line.
///
/// This was a sentence: "write one in the rule grammar, for example
/// `read(./src/main.rs)` or `net(domain: docs.rs)`. The aspects are tool, mcp,
/// skill, \u2026" - four clauses and a fourteen-item list, wrapped by the terminal
/// wherever it ran out. Everything a person needs was in it and none of it was
/// findable. Here each example is a line, and the part you type is set apart
/// from the part explaining it.
fn not_a_call(headline: &str) -> style::Report {
    style::Report::failure(headline.to_owned())
        .step("a file", "read(./src/main.rs)")
        .step("a host", "net(domain: docs.rs)")
        .step("a command", "spawn(cargo: cargo test)")
        .note(format!("the aspects are {ASPECTS}"))
}

/// Every aspect the rule grammar knows, for the line that lists them.
const ASPECTS: &str = "tool, mcp, skill, ext, mode, read, write, spawn, net, creds, ui, \
                       render, mem.read, mem.write";

/// The rule grammar, read as a *call*: `write(./src/main.rs)`,
/// `net(domain: docs.rs)`, `spawn(cargo: cargo test)`.
///
/// The same spelling `PendingCall::match_text` prints and an audit record
/// carries, so what a person types to ask about a call is what they read back
/// afterwards.
fn parse_call(text: &str) -> Result<PendingCall, String> {
    let trimmed = text.trim();
    let (word, inner) = match trimmed.split_once('(') {
        Some((word, rest)) => {
            let rest = rest.trim_end();
            let inner = rest
                .strip_suffix(')')
                .ok_or_else(|| format!("`{text}`: the closing `)` is missing"))?;
            (word.trim(), inner.trim())
        }
        // One thought: what is wrong. The ways forward are `not_a_call`'s,
        // because they are a list and a list written as a sentence stops being
        // read.
        None => return Err(format!("`{text}` is not a call")),
    };

    let aspect = orrery_policy::parse::aspect_of(word)
        .ok_or_else(|| format!("`{word}` is not an aspect"))?;
    if inner.is_empty() {
        return Err(format!(
            "`{text}` names no target: a call is one thing, not a pattern"
        ));
    }

    // `net(domain: x)` and `net(url: x)` are how the grammar writes a host.
    if aspect == Aspect::Net {
        if let Some(rest) = inner
            .strip_prefix("domain:")
            .or_else(|| inner.strip_prefix("url:"))
        {
            return Ok(PendingCall::new(aspect, rest.trim()));
        }
    }
    // `spawn(git status, param:cwd=../other)`: the folder it runs in.
    if aspect == Aspect::Spawn
        && let Some((line, folder)) = inner.rsplit_once("param:cwd=")
        && let Some(line) = line.trim_end().strip_suffix(',')
    {
        return Ok(PendingCall::new(aspect, line.trim()).with_param("cwd", folder.trim()));
    }
    // `spawn(cargo: cargo test)`, `tool(git.status: …)` — an id and the tool's
    // own specifier.
    if matches!(aspect, Aspect::Tool | Aspect::Mcp | Aspect::Spawn) {
        if let Some((head, tail)) = split_specifier(inner) {
            return Ok(PendingCall::new(aspect, head).with_specifier(tail));
        }
    }
    Ok(PendingCall::new(aspect, inner))
}

/// A command's folder as a run reads it: its links followed, inside the workspace or not.
fn in_its_folder(call: PendingCall, root: &std::path::Path) -> Result<PendingCall, String> {
    use orrery_policy::r#match::{is_network_or_device, real_path};
    let Some(folder) = call.params.get("cwd").cloned() else {
        return Ok(call);
    };
    if is_network_or_device(&folder) {
        return Err(format!(
            "`{folder}` is a network or device path: no command starts there"
        ));
    }
    let real = real_path(&folder, root);
    if real.as_os_str().is_empty() {
        return Err(format!(
            "`{folder}` leads to no folder: no command starts there"
        ));
    }
    let call = call.in_folder(&real, &[root]);
    if call.elsewhere && is_network_or_device(&real.to_string_lossy()) {
        return Err(format!(
            "`{folder}` leads to a network or device path: no command starts there"
        ));
    }
    Ok(call)
}

/// `shell.exec: npm run build` splits; `C:\src\main.rs` does not.
fn split_specifier(term: &str) -> Option<(&str, &str)> {
    let (head, tail) = term.split_once(':')?;
    let (head, tail) = (head.trim(), tail.trim());
    if head.is_empty() || tail.is_empty() {
        return None;
    }
    head.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .then_some((head, tail))
}

fn verdict_word(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Allow => "allow",
        Verdict::Ask => "ask",
        Verdict::Deny => "deny",
        _ => "unknown",
    }
}

fn rule_json(rule: &RuleMatch) -> serde_json::Value {
    serde_json::json!({
        "id": rule.id.to_string(),
        "text": rule.text,
        "list": rule.list.keyword(),
        "layer": format!("{:?}", rule.layer).to_lowercase(),
        "file": rule.file.display().to_string(),
        "line": rule.line,
        "matched": rule.matched,
    })
}

/// The same answer as the printed one, as one JSON object on one line.
fn json(explanation: &Explanation) -> serde_json::Value {
    serde_json::json!({
        "subject": explanation.subject.to_string(),
        "request": explanation.request,
        "verdict": verdict_word(explanation.verdict),
        "reason": explanation.reason,
        "rule": explanation.rule.as_ref().map(rule_json),
        "considered": explanation.considered.iter().map(rule_json).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_subject_is_read_or_named() {
        assert_eq!(parse_subject(None).expect("the default"), Subject::Agent);
        assert_eq!(
            parse_subject(Some("agent:planner")).expect("a sub-agent"),
            Subject::SubAgent("planner".to_owned())
        );
        let e = parse_subject(Some("planner")).expect_err("not a subject");
        assert!(e.contains("agent:<name>"), "{e}");
    }

    #[test]
    fn a_call_is_read_in_the_rule_grammar() {
        let call = parse_call("read(./src/main.rs)").expect("a path call");
        assert_eq!(call.aspect, Aspect::Read);
        assert_eq!(call.target, "./src/main.rs");
        assert_eq!(call.match_text(), "read(./src/main.rs)");

        let net = parse_call("net(domain: docs.rs)").expect("a host call");
        assert_eq!(net.target, "docs.rs");

        let spawn = parse_call("spawn(cargo: cargo test)").expect("a command call");
        assert_eq!(spawn.target, "cargo");
        assert_eq!(spawn.specifier.as_deref(), Some("cargo test"));
    }

    #[test]
    fn a_command_can_name_its_folder() {
        let call = parse_call("spawn(git log, param:cwd=..)").expect("a command call");
        assert_eq!(call.target, "git log");
        let call = in_its_folder(call, &std::env::temp_dir()).expect("a folder");
        assert!(call.elsewhere, "{call:?}");
    }

    #[test]
    fn a_windows_path_is_not_a_specifier() {
        let call = parse_call(r"read(C:\src\main.rs)").expect("a path call");
        assert_eq!(call.target, r"C:\src\main.rs");
        assert!(call.specifier.is_none(), "the drive letter is not an id");
    }

    /// The advice moved out of the error string and into a [`Report`], so it
    /// is asked for here where it is now written: one example per line, with
    /// the part you type set apart from the part explaining it.
    #[test]
    fn what_is_not_a_call_says_what_one_looks_like() {
        let e = parse_call("rm -rf /").expect_err("not a call");
        assert!(e.contains("rm -rf /"), "the text is quoted back: {e}");
        let advice = not_a_call(&e).render();
        assert!(advice.contains("read(./src/main.rs)"), "{advice}");
        assert!(advice.contains("net(domain: docs.rs)"), "{advice}");
        assert!(
            advice.contains("mem.write"),
            "the aspects are named: {advice}"
        );
        assert_eq!(
            advice.lines().count(),
            5,
            "headline, three examples, one note: {advice}"
        );

        let e = parse_call("fly(./x)").expect_err("not an aspect");
        assert!(e.contains("not an aspect"), "{e}");
    }
}
