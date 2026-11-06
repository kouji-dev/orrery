//! A run: the inbox input joins, the holds that keep it alive, and the rule
//! that says when it is over (decision 0008 §1).
//!
//! ```text
//!  send(input, steer)  ──► next-step list ──► claimed at the next pass boundary
//!  send(input, inject) ──► next-step list ──► same, but never wakes an idle run
//!  send(input, queue)  ──► next-task list ──► its own turn, after this one
//!
//!  a turn ends ─► next-step empty? ─► next-task empty? ─► no holds? ─► Completed
//!                     │ no                 │ no               │ no
//!                  another pass        another turn      wait for a release
//! ```
//!
//! # Data decides
//!
//! Nothing returns "continue". Whoever wants the run to go on — the person, a
//! hook, a driver, another agent — sends input or takes a hold, and the run
//! re-reads its inbox. The order listeners run in cannot change the outcome,
//! and the budget is checked before every pass, so a listener that always
//! sends still stops at the cap (invariant 6).

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use orrery_proto::{InputSource, RunStop, SendTarget, UserInput};
use orrery_session::BranchLease;
use parking_lot::Mutex;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use crate::budget::TurnBudget;
use crate::error::KernelError;
use crate::turn::{Kernel, TurnCancel, TurnInput, TurnOutcome};

/// The loop driver (decision 0009 q3, settled in plan 27 step 2).
///
/// A driver decides **what comes next** when a task of the run ends: the next
/// input, or nothing, which lets the run end. It decides nothing else. The
/// kernel keeps every step's policy check, budget and log, so a driver that
/// always answers still stops at the run's cap (invariant 6). "Plan, then act,
/// then verify" is a driver that answers twice.
#[async_trait::async_trait]
pub trait Driver: Send + Sync {
    /// A task just ended with `last` as the agent's last word; the run has
    /// finished `tasks` tasks. Return the next input, or `None`.
    async fn after_task(&self, last: &str, tasks: u32) -> Option<UserInput>;
}

/// What happened to an inbox, for whoever records it (decision 0011 §3):
/// with these, what was waiting when a session closed can be delivered again.
#[derive(Clone, Debug, PartialEq)]
pub enum InboxEvent {
    /// Input arrived.
    Sent(Pending),
    /// Input left: into a step, or dropped because the run stopped.
    Claimed(Vec<u64>),
}

/// Told of every [`InboxEvent`], in order.
pub type InboxObserver = Arc<dyn Fn(&InboxEvent) + Send + Sync>;

/// One piece of input waiting in an inbox.
#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    /// Its id within the inbox, in arrival order.
    pub id: u64,
    /// What was sent.
    pub input: UserInput,
    /// Who sent it.
    pub source: InputSource,
    /// Where it was aimed.
    pub target: SendTarget,
}

#[derive(Debug, Default)]
struct Lists {
    /// `steer` and `inject`, claimed together at the next pass boundary.
    next_step: VecDeque<Pending>,
    /// `queue`: one per turn, after the current one.
    next_task: VecDeque<Pending>,
    /// Whether the run is still taking input. False once it has stopped, so a
    /// late send starts a new run instead of joining a finished one.
    open: bool,
}

/// A run's pending input and its holds.
///
/// Shared (`Arc`) between the loop that drains it and everyone who may send
/// to it: the host on behalf of the person, an extension, another agent.
pub struct Inbox {
    lists: Mutex<Lists>,
    holds: AtomicUsize,
    changed: Notify,
    /// How the run should end when it is next stopped, set by whoever stops it
    /// on purpose: a cap exceeded (decision 0010), a denial marked fatal.
    stop: Mutex<Option<RunStop>>,
    next_id: std::sync::atomic::AtomicU64,
    observer: Mutex<Option<InboxObserver>>,
}

impl std::fmt::Debug for Inbox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Inbox")
            .field("pending", &self.pending())
            .field("holds", &self.holds())
            .finish_non_exhaustive()
    }
}

impl Default for Inbox {
    fn default() -> Self {
        Self::new()
    }
}

impl Inbox {
    /// An open, empty inbox.
    #[must_use]
    pub fn new() -> Self {
        Self {
            lists: Mutex::new(Lists {
                open: true,
                ..Lists::default()
            }),
            holds: AtomicUsize::new(0),
            changed: Notify::new(),
            stop: Mutex::new(None),
            next_id: std::sync::atomic::AtomicU64::new(1),
            observer: Mutex::new(None),
        }
    }

    /// Be told of every send and claim.
    pub fn observe(&self, observer: InboxObserver) {
        *self.observer.lock() = Some(observer);
    }

    fn tell(&self, event: &InboxEvent) {
        let observer = self.observer.lock().clone();
        if let Some(o) = observer {
            o(event);
        }
    }

    fn claimed(&self, items: &[Pending]) {
        if !items.is_empty() {
            self.tell(&InboxEvent::Claimed(items.iter().map(|p| p.id).collect()));
        }
    }

    /// Say how the run ends when it is stopped. The caller then cancels the
    /// run; the run reports this instead of a plain cancellation. The first
    /// reason wins.
    pub fn set_stop(&self, stop: RunStop) {
        self.stop.lock().get_or_insert(stop);
    }

    fn take_stop(&self) -> Option<RunStop> {
        self.stop.lock().take()
    }

    /// Put input in the list its target names.
    ///
    /// Returns `false` when the run has already stopped taking input: the
    /// caller starts a new run with it instead.
    pub fn send(&self, input: UserInput, source: InputSource, target: SendTarget) -> bool {
        self.send_tracked(input, source, target).is_some()
    }

    /// [`Inbox::send`], saying which id the input got, so the sender can
    /// [`withdraw`](Inbox::withdraw) it. `None` when the run has stopped
    /// taking input.
    pub fn send_tracked(
        &self,
        input: UserInput,
        source: InputSource,
        target: SendTarget,
    ) -> Option<u64> {
        let mut lists = self.lists.lock();
        if !lists.open {
            return None;
        }
        let pending = Pending {
            id: self.next_id.fetch_add(1, Ordering::SeqCst),
            input,
            source,
            target,
        };
        match target {
            SendTarget::Queue => lists.next_task.push_back(pending.clone()),
            _ => lists.next_step.push_back(pending.clone()),
        }
        let id = pending.id;
        drop(lists);
        self.tell(&InboxEvent::Sent(pending));
        self.changed.notify_one();
        Some(id)
    }

    /// Take back input nobody has claimed yet (decision 0030: a report that
    /// `wait_for` handed over is not delivered again from the queue).
    /// Recorded as claimed. `false` when it was claimed already.
    pub fn withdraw(&self, id: u64) -> bool {
        let taken = {
            let mut lists = self.lists.lock();
            let from_task = lists.next_task.iter().position(|p| p.id == id);
            match from_task {
                Some(i) => lists.next_task.remove(i),
                None => {
                    let i = lists.next_step.iter().position(|p| p.id == id);
                    i.and_then(|i| lists.next_step.remove(i))
                }
            }
        };
        match taken {
            Some(item) => {
                self.claimed(std::slice::from_ref(&item));
                self.changed.notify_one();
                true
            }
            None => false,
        }
    }

    /// Everything aimed at the next step, in the order it arrived.
    pub fn take_next_step(&self) -> Vec<Pending> {
        let taken: Vec<Pending> = self.lists.lock().next_step.drain(..).collect();
        self.claimed(&taken);
        taken
    }

    /// Whether anything waits for the next step.
    #[must_use]
    pub fn has_next_step(&self) -> bool {
        !self.lists.lock().next_step.is_empty()
    }

    /// The next queued task, if any.
    pub fn take_next_task(&self) -> Option<Pending> {
        let taken = self.lists.lock().next_task.pop_front();
        if let Some(t) = &taken {
            self.claimed(std::slice::from_ref(t));
        }
        taken
    }

    /// How many items are pending, of each kind: `(next step, next task)`.
    #[must_use]
    pub fn pending(&self) -> (usize, usize) {
        let lists = self.lists.lock();
        (lists.next_step.len(), lists.next_task.len())
    }

    /// Keep the run alive until the returned hold is dropped.
    #[must_use = "the hold is released when it is dropped"]
    pub fn hold(self: &Arc<Self>, why: impl Into<String>) -> Hold {
        self.holds.fetch_add(1, Ordering::SeqCst);
        Hold {
            inbox: Arc::clone(self),
            why: why.into(),
        }
    }

    /// How many holds are taken.
    #[must_use]
    pub fn holds(&self) -> usize {
        self.holds.load(Ordering::SeqCst)
    }

    /// Close the inbox if nothing is left to do, atomically with the check.
    ///
    /// The completion rule of decision 0008: nothing for the next step,
    /// nothing queued, no hold. Returns `true` when it closed; a send that
    /// races it either lands before (and this returns `false`) or is refused
    /// after (and starts a new run).
    pub fn close_if_idle(&self) -> bool {
        let mut lists = self.lists.lock();
        let idle = lists.next_step.is_empty()
            && lists.next_task.is_empty()
            && self.holds.load(Ordering::SeqCst) == 0;
        if idle {
            lists.open = false;
        }
        idle
    }

    /// Put claimed input back at the front of the next step, in order.
    pub fn put_back(&self, items: Vec<Pending>) {
        let mut lists = self.lists.lock();
        for item in items.iter().rev() {
            lists.next_step.push_front(item.clone());
        }
        drop(lists);
        // Back in the inbox: as far as a record goes, sent again.
        for item in items {
            self.tell(&InboxEvent::Sent(item));
        }
    }

    /// Close the inbox whatever is in it: the run stopped early. Returns what
    /// was still pending, so the caller can say so.
    pub fn close(&self) -> Vec<Pending> {
        let mut lists = self.lists.lock();
        lists.open = false;
        let mut left: Vec<Pending> = lists.next_step.drain(..).collect();
        left.extend(lists.next_task.drain(..));
        drop(lists);
        self.claimed(&left);
        left
    }

    /// Whether the run still takes input.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.lists.lock().open
    }

    /// Wait until something is sent or a hold is released.
    pub async fn changed(&self) {
        self.changed.notified().await;
    }

    fn release(&self) {
        self.holds.fetch_sub(1, Ordering::SeqCst);
        self.changed.notify_one();
    }
}

/// A reason a run stays alive: a background task, a timer, a sub-agent.
///
/// Released when dropped.
#[derive(Debug)]
pub struct Hold {
    inbox: Arc<Inbox>,
    why: String,
}

impl Hold {
    /// What it was taken for.
    #[must_use]
    pub fn why(&self) -> &str {
        &self.why
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.inbox.release();
    }
}

impl Kernel {
    /// Run a task to its end: the first input's turn, then whatever joins it.
    ///
    /// Input sent to `inbox` while a turn works is claimed at the next pass
    /// boundary (`steer`, `inject`) or becomes its own turn afterwards
    /// (`queue`). The run is over when nothing waits for the next step,
    /// nothing is queued and no hold is taken — or when a turn stops early,
    /// which stops the run with it and closes the inbox.
    ///
    /// **One budget for the whole run**, so a hook or a driver that keeps
    /// sending input still stops at the cap (invariant 6).
    ///
    /// # Errors
    ///
    /// [`KernelError`] only when the harness itself broke, as for
    /// [`Kernel::run_turn`]. Every way a run can end is a [`RunStop`].
    pub async fn run(
        &self,
        lease: BranchLease,
        first: TurnInput,
        inbox: Arc<Inbox>,
        cancel: CancellationToken,
    ) -> Result<RunStop, KernelError> {
        self.run_within(lease, first, inbox, cancel, None).await
    }

    /// [`Kernel::run`] under a budget other than the kernel's own: a
    /// sub-agent's share of its parent's (decision 0011).
    ///
    /// # Errors
    ///
    /// As [`Kernel::run`].
    pub async fn run_within(
        &self,
        lease: BranchLease,
        first: TurnInput,
        inbox: Arc<Inbox>,
        cancel: CancellationToken,
        budget: Option<orrery_proto::Budget>,
    ) -> Result<RunStop, KernelError> {
        self.run_as(lease, first, inbox, cancel, budget, None).await
    }

    /// [`Kernel::run_within`], asking `model` instead of the session's model:
    /// a sub-agent spawned with one of its own (decision 0010 §6).
    ///
    /// # Errors
    ///
    /// As [`Kernel::run`].
    pub async fn run_as(
        &self,
        lease: BranchLease,
        first: TurnInput,
        inbox: Arc<Inbox>,
        cancel: CancellationToken,
        budget: Option<orrery_proto::Budget>,
        model: Option<String>,
    ) -> Result<RunStop, KernelError> {
        self.run_as_agent(lease, first, inbox, cancel, budget, model, None)
            .await
    }

    /// [`Kernel::run_as`], for an agent with its own system prompt (decision
    /// 0021): composed like any agent's, after the harness's own prompt —
    /// never in place of it.
    ///
    /// # Errors
    ///
    /// As [`Kernel::run`].
    #[allow(clippy::too_many_arguments)]
    pub async fn run_as_agent(
        &self,
        lease: BranchLease,
        first: TurnInput,
        inbox: Arc<Inbox>,
        cancel: CancellationToken,
        budget: Option<orrery_proto::Budget>,
        model: Option<String>,
        system_prompt: Option<String>,
    ) -> Result<RunStop, KernelError> {
        let agent = first.scope.agent.clone();
        let branch = lease.branch();
        let run = crate::turn::CURRENT_AGENT
            .scope(agent, self.run_inner(lease, first, &inbox, cancel, budget));
        let run = crate::turn::CURRENT_BRANCH.scope(branch, run);
        let run = async move {
            match system_prompt {
                Some(p) => crate::turn::AGENT_SYSTEM_PROMPT.scope(p, run).await,
                None => run.await,
            }
        };
        let stop = match model {
            Some(model) => crate::turn::MODEL_OVERRIDE.scope(model, run).await,
            None => run.await,
        };
        match stop {
            // Stopped on purpose, for a reason somebody wrote down.
            Ok(RunStop::Cancelled { reason, usage }) => Ok(inbox
                .take_stop()
                .map_or(RunStop::Cancelled { reason, usage }, |s| {
                    with_usage(s, usage)
                })),
            other => other,
        }
    }

    async fn run_inner(
        &self,
        lease: BranchLease,
        first: TurnInput,
        inbox: &Arc<Inbox>,
        cancel: CancellationToken,
        budget: Option<orrery_proto::Budget>,
    ) -> Result<RunStop, KernelError> {
        let inbox = Arc::clone(inbox);
        let cancel = TurnCancel::new(cancel);
        let mut budget = TurnBudget::new(budget.unwrap_or(self.config().budget))
            .priced(self.model(), self.prices());
        let mut input = first;
        let mut text = String::new();
        let mut tasks: u32 = 0;
        loop {
            let outcome = match self
                .run_turn_on(&lease, input.clone(), &cancel, &mut budget, Some(&inbox))
                .await
            {
                Ok(outcome) => outcome,
                Err(e) => {
                    inbox.close();
                    return Err(e);
                }
            };
            match outcome {
                TurnOutcome::Completed { text: last, .. } => {
                    if !last.is_empty() {
                        text = last;
                    }
                    tasks += 1;
                    // The driver's say: input for the next task, queued like
                    // anyone else's, so data still decides.
                    if let Some(driver) = self.driver()
                        && let Some(next) = driver.after_task(&text, tasks).await
                    {
                        inbox.send(
                            next,
                            InputSource::Extension {
                                id: "driver".to_owned(),
                            },
                            SendTarget::Queue,
                        );
                    }
                }
                other => {
                    inbox.close();
                    return Ok(stop_of(other));
                }
            }
            // The turn is over. What comes next is decided by the inbox alone.
            let next = loop {
                if let Some(task) = inbox.take_next_task() {
                    break (task.input, origin_of(&task.source));
                }
                let mut step = inbox.take_next_step();
                if !step.is_empty() {
                    // Arrived between the turn's last pass and here: it opens
                    // the next turn, and anything after it is claimed at that
                    // turn's first pass boundary.
                    let head = step.remove(0);
                    inbox.put_back(step);
                    break (head.input, origin_of(&head.source));
                }
                if inbox.close_if_idle() {
                    return Ok(RunStop::Completed {
                        usage: *budget.spent(),
                        text,
                    });
                }
                // Only holds keep it alive: wait for a release or new input,
                // without spending anything.
                tokio::select! {
                    biased;
                    () = cancel.token().cancelled() => {
                        inbox.close();
                        return Ok(RunStop::Cancelled {
                            reason: cancel.reason(),
                            usage: *budget.spent(),
                        });
                    }
                    () = inbox.changed() => {}
                }
            };
            let (next, by) = next;
            input = TurnInput {
                input: next,
                by,
                ..input
            };
        }
    }
}

/// Who sent a pending input, as its stored row says (decision 0076 §1).
pub(crate) fn origin_of(source: &InputSource) -> orrery_proto::Origin {
    match source {
        InputSource::Agent { id } => orrery_proto::Origin::Agent { id: id.clone() },
        InputSource::Extension { id } => orrery_proto::Origin::Extension {
            id: id.clone(),
            via: orrery_proto::Via::Input,
        },
        _ => orrery_proto::Origin::Person,
    }
}

/// A stop set by whoever stopped the run, carrying what the run had cost.
fn with_usage(stop: RunStop, spent: orrery_proto::Usage) -> RunStop {
    match stop {
        RunStop::LimitExceeded {
            key, asked, limit, ..
        } => RunStop::LimitExceeded {
            key,
            asked,
            limit,
            usage: spent,
        },
        RunStop::Denied { rule, reason, .. } => RunStop::Denied {
            rule,
            reason,
            usage: spent,
        },
        RunStop::Failed { code, message, .. } => RunStop::Failed {
            code,
            message,
            usage: spent,
        },
        RunStop::Closed { .. } => RunStop::Closed { usage: spent },
        other => other,
    }
}

/// A turn that stopped early, as the run's stop.
fn stop_of(outcome: TurnOutcome) -> RunStop {
    match outcome {
        TurnOutcome::Completed { usage, text, .. } => RunStop::Completed { usage, text },
        TurnOutcome::StoppedByBudget {
            kind,
            usage,
            detail,
            ..
        } => RunStop::BudgetExhausted {
            budget: kind,
            usage,
            detail,
        },
        TurnOutcome::Cancelled { reason, usage, .. } => RunStop::Cancelled { reason, usage },
        TurnOutcome::NeedsLogin { reason } => RunStop::NeedsLogin { reason },
        TurnOutcome::Failed {
            code,
            message,
            usage,
            ..
        } => RunStop::Failed {
            code,
            message,
            usage,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> UserInput {
        UserInput::text(s)
    }

    #[test]
    fn steer_and_inject_go_to_the_next_step_queue_to_the_next_task() {
        let inbox = Inbox::new();
        assert!(inbox.send(text("a"), InputSource::Person, SendTarget::Steer));
        assert!(inbox.send(text("b"), InputSource::Person, SendTarget::Queue));
        assert!(inbox.send(text("c"), InputSource::Person, SendTarget::Inject));
        assert_eq!(inbox.pending(), (2, 1));
        let step: Vec<_> = inbox
            .take_next_step()
            .into_iter()
            .map(|p| p.input.text)
            .collect();
        assert_eq!(step, ["a", "c"]);
        assert_eq!(inbox.take_next_task().unwrap().input.text, "b");
        assert_eq!(inbox.pending(), (0, 0));
    }

    #[test]
    fn a_hold_keeps_the_run_open_until_dropped() {
        let inbox = Arc::new(Inbox::new());
        let hold = inbox.hold("sub-agent");
        assert_eq!(hold.why(), "sub-agent");
        assert!(!inbox.close_if_idle());
        drop(hold);
        assert!(inbox.close_if_idle());
    }

    /// Decision 0030: a queued report handed over elsewhere is withdrawn,
    /// recorded as claimed; one already claimed cannot be.
    #[test]
    fn queued_input_can_be_withdrawn_once() {
        let inbox = Inbox::new();
        let seen = Arc::new(parking_lot::Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        inbox.observe(Arc::new(move |e: &InboxEvent| log.lock().push(e.clone())));
        let a = inbox
            .send_tracked(text("report"), InputSource::Person, SendTarget::Queue)
            .unwrap();
        let b = inbox
            .send_tracked(text("later"), InputSource::Person, SendTarget::Queue)
            .unwrap();
        assert!(inbox.withdraw(a));
        assert!(!inbox.withdraw(a), "only once");
        assert_eq!(inbox.pending(), (0, 1));
        assert!(matches!(seen.lock().last(), Some(InboxEvent::Claimed(ids)) if ids == &vec![a]));
        assert_eq!(inbox.take_next_task().map(|p| p.id), Some(b));
        assert!(!inbox.withdraw(b), "claimed already");
    }

    #[test]
    fn a_closed_inbox_refuses_input_so_it_starts_a_new_run() {
        let inbox = Inbox::new();
        assert!(inbox.close_if_idle());
        assert!(!inbox.send(text("late"), InputSource::Person, SendTarget::Steer));
    }

    #[test]
    fn pending_input_blocks_completion() {
        let inbox = Inbox::new();
        inbox.send(text("more"), InputSource::Person, SendTarget::Queue);
        assert!(!inbox.close_if_idle());
        assert!(inbox.is_open());
        let left = inbox.close();
        assert_eq!(left.len(), 1);
        assert!(!inbox.is_open());
    }
}
