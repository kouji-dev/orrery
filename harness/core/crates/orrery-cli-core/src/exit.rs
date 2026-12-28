//! Process exit codes. A CI script's response to 3, 4 and 5 is different, so
//! they are distinct (`17-cli.md`, exit-code table).

use orrery_proto::{Outcome, RunStop};

/// The exit codes the `orrery` binary may return.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum Exit {
    /// Success.
    Ok = 0,
    /// The task is not done: a grader or gate said no, the `--until` command
    /// never passed, or the run was closed or cancelled.
    TaskFailed = 1,
    /// Usage error, including a subcommand that is not implemented yet.
    Usage = 2,
    /// A budget was exceeded.
    Budget = 3,
    /// Denied by policy, with no fallback.
    Denied = 4,
    /// A provider needs a login.
    NeedsLogin = 5,
    /// The kernel or the transport failed.
    Kernel = 6,
}

impl Exit {
    /// Terminate the process with this code.
    pub fn exit(self) -> ! {
        std::process::exit(self as i32)
    }

    /// The code for a run that ended.
    ///
    /// `tools` is every tool outcome the turn settled, in order. It is needed
    /// because a denial is not a turn outcome: the kernel appends
    /// [`Outcome::Denied`] and asks the model again, so a turn whose work was
    /// refused still reports `Completed`.
    ///
    /// **Decided here:** the last tool call is what decides. A turn that was
    /// denied and then found another way is not a denied turn — it is a turn
    /// with a fallback, and it exits 0. A turn whose *last* call was refused
    /// had no fallback, and that is exit 4. Anything else would make the code
    /// depend on how many times the model tried.
    #[must_use]
    pub fn from_run(stop: &RunStop, tools: &[Outcome]) -> Exit {
        match stop {
            RunStop::Completed { .. } => {
                if matches!(tools.last(), Some(Outcome::Denied { .. })) {
                    Exit::Denied
                } else {
                    Exit::Ok
                }
            }
            // A cap in config is a ceiling like a budget: raise it or ask for
            // less (decision 0010).
            RunStop::BudgetExhausted { .. } | RunStop::LimitExceeded { .. } => Exit::Budget,
            RunStop::Denied { .. } => Exit::Denied,
            RunStop::NeedsLogin { .. } => Exit::NeedsLogin,
            // Somebody stopped it, so the task did not get done — but nothing
            // broke. `1`, the same code a grader's "no" gets.
            RunStop::Cancelled { .. } => Exit::TaskFailed,
            // Left before it finished (decision 0028): not done, not broken.
            RunStop::Closed { .. } => Exit::TaskFailed,
            RunStop::Failed { .. } => Exit::Kernel,
            // `RunStop` is `#[non_exhaustive]`. An ending this build has
            // not been taught about is not a success.
            _ => Exit::Kernel,
        }
    }
}

/// Report that a subcommand is present in the tree but not implemented in this
/// build, naming the plan file that will implement it, and exit [`Exit::Usage`].
///
/// **stdout is data, stderr is narration**: this writes to stderr only, so
/// `--json` stdout stays parseable even for a command that does nothing yet.
///
/// # It has no callers, on purpose
///
/// As of 2026-09-19 every subcommand in the tree is implemented, so nothing
/// calls this. It is kept, rather than deleted, because the discipline it
/// encodes is the reason the tree was complete from phase 0: a command that has
/// not landed exits 2 on **stderr** naming the plan that owns it, instead of
/// being absent from `--help` or printing a stack trace. The next command to be
/// sketched ahead of its implementation should use it. `exit::tests` keeps it
/// honest.
#[allow(dead_code)]
pub fn not_implemented(plan: &str) -> ! {
    eprintln!("not implemented in this build — see harness/docs/plans/{plan}");
    Exit::Usage.exit()
}

/// Print a failure on stderr and exit with `code`.
///
/// Every diagnostic in the binary passes through here, which is why the prefix
/// is coloured here and nowhere else: one edit changes how failure looks
/// everywhere, and no call site has to remember `NO_COLOR` or a pipe.
pub fn fail(code: Exit, message: impl std::fmt::Display) -> ! {
    eprintln!("{} {message}", crate::style::bad("orrery:"));
    code.exit()
}

/// The same, for a diagnostic that has more to say than one line.
///
/// A [`Report`](crate::style::Report) lays the ways forward out one per line
/// with the typed part set apart from the prose about it. Use it whenever the
/// honest answer is "here are three things you could do" - that is a list, and
/// writing a list as a sentence is how it stops being read.
pub fn fail_with(code: Exit, report: &crate::style::Report) -> ! {
    report.eprint();
    code.exit()
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_proto::{BudgetKind, CancelReason, RuleId, Usage};

    fn completed() -> RunStop {
        RunStop::Completed {
            usage: Usage::default(),
            text: "done".to_owned(),
        }
    }

    #[test]
    fn a_clean_turn_is_zero() {
        assert_eq!(Exit::from_run(&completed(), &[]), Exit::Ok);
        assert_eq!(
            Exit::from_run(&completed(), &[Outcome::ok()]),
            Exit::Ok,
            "a tool that worked does not change the code"
        );
    }

    #[test]
    fn a_ceiling_is_three() {
        let outcome = RunStop::BudgetExhausted {
            budget: BudgetKind::Turns,
            usage: Usage::default(),
            detail: None,
        };
        assert_eq!(Exit::from_run(&outcome, &[]), Exit::Budget);
    }

    #[test]
    fn a_denial_with_no_fallback_is_four() {
        let denied = Outcome::Denied {
            rule: RuleId::new(),
            reason: "no rule allows read(/etc/hosts)".to_owned(),
        };
        assert_eq!(
            Exit::from_run(&completed(), std::slice::from_ref(&denied)),
            Exit::Denied
        );
        assert_eq!(
            Exit::from_run(&completed(), &[denied, Outcome::ok()]),
            Exit::Ok,
            "a denial the model worked around is not a denied turn"
        );
    }

    #[test]
    fn needing_a_login_is_five() {
        let outcome = RunStop::NeedsLogin {
            reason: "no api key is configured".to_owned(),
        };
        assert_eq!(Exit::from_run(&outcome, &[]), Exit::NeedsLogin);
    }

    #[test]
    fn a_cancellation_is_one_and_a_break_is_six() {
        let cancelled = RunStop::Cancelled {
            reason: CancelReason::User,
            usage: Usage::default(),
        };
        assert_eq!(Exit::from_run(&cancelled, &[]), Exit::TaskFailed);
        let failed = RunStop::Failed {
            code: "provider.unavailable".to_owned(),
            message: "the provider gave up".to_owned(),
            usage: Usage::default(),
        };
        assert_eq!(Exit::from_run(&failed, &[]), Exit::Kernel);
    }

    #[test]
    fn a_cap_is_a_ceiling_and_a_stopping_denial_is_four() {
        let capped = RunStop::LimitExceeded {
            key: "extensions.subagents.max_children".to_owned(),
            asked: 5,
            limit: 3,
            usage: Usage::default(),
        };
        assert_eq!(Exit::from_run(&capped, &[]), Exit::Budget);
        let denied = RunStop::Denied {
            rule: "r1".to_owned(),
            reason: "no".to_owned(),
            usage: Usage::default(),
        };
        assert_eq!(Exit::from_run(&denied, &[]), Exit::Denied);
    }
}
