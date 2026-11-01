//! The run's event bus (decision 0014 §5, plan 29 step 2).
//!
//! Core publishes what happens in a run — agents spawned and changing, messages
//! between them, waits, locks, extension state — on one bus. Anyone may
//! subscribe, filtered by kind: an extension through [`ExtCtx::events`], an
//! out-of-process one over RPC (`events/subscribe`), the host.
//!
//! - A subscriber **observes**. It cannot block the run or change an event:
//!   gates are the kernel's interceptors, and extension policies only narrow.
//! - A subscriber that falls behind is told how many events it missed
//!   ([`Received::Lagged`]), and carries on from the newest. It never slows
//!   the run: publishing does not wait for anyone.
//! - Dropping a [`Subscription`] unsubscribes.
//!
//! One key's value over time is [`ExtCtx::watch`] (decision 0016); this is
//! everything, by kind.
//!
//! [`ExtCtx::events`]: crate::offer::ExtCtx::events
//! [`ExtCtx::watch`]: crate::offer::ExtCtx::watch

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::broadcast;

/// How many events a subscriber may be behind before it lags.
pub const CAPACITY: usize = 256;

/// What an event is about. More kinds may come (decision 0074): a `match`
/// outside this crate needs a `_` arm.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EventKind {
    /// A run started or ended.
    Run,
    /// An agent was spawned, or its status or availability changed.
    Agent,
    /// A message went between agents, or input reached an inbox.
    Message,
    /// An agent began waiting on others.
    Wait,
    /// A lock or a claim was taken or given back.
    Lock,
    /// An extension wrote a state key.
    State,
    /// A session opened, resumed or closed: ids only.
    Session,
    /// A turn started or settled: its usage and how it ended.
    Turn,
    /// A tool call started or settled: the tool, the outcome's kind, the
    /// duration, the parent call — never its output.
    Tool,
    /// The context was compacted, or turns were left out of it: counts and
    /// the compaction's cost.
    Context,
}

impl EventKind {
    /// Every kind, for "subscribe to everything".
    pub const ALL: [EventKind; 10] = [
        EventKind::Run,
        EventKind::Agent,
        EventKind::Message,
        EventKind::Wait,
        EventKind::Lock,
        EventKind::State,
        EventKind::Session,
        EventKind::Turn,
        EventKind::Tool,
        EventKind::Context,
    ];

    /// Its wire word: `run`, `agent`, `message`, `wait`, `lock`, `state`,
    /// `session`, `turn`, `tool`, `context`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            EventKind::Run => "run",
            EventKind::Agent => "agent",
            EventKind::Message => "message",
            EventKind::Wait => "wait",
            EventKind::Lock => "lock",
            EventKind::State => "state",
            EventKind::Session => "session",
            EventKind::Turn => "turn",
            EventKind::Tool => "tool",
            EventKind::Context => "context",
        }
    }

    /// A kind by its wire word.
    ///
    /// # Errors
    ///
    /// The word, and the kinds that exist, when it names none.
    pub fn parse(word: &str) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|k| k.as_str() == word)
            .ok_or_else(|| {
                format!(
                    "no event kind `{word}`; these exist: {}",
                    Self::ALL.map(EventKind::as_str).join(", ")
                )
            })
    }
}

/// One thing that happened in a run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BusEvent {
    /// What it is about.
    pub kind: EventKind,
    /// What happened, in one word within the kind: `spawned`, `changed`,
    /// `sent`, `waiting`, `claimed`, `released`, `locked`, `unlocked`,
    /// `written`, `started`, `ended`.
    pub what: String,
    /// The agent it concerns, when one does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// The rest, as JSON.
    #[serde(default)]
    pub detail: Value,
}

impl BusEvent {
    /// An event of `kind`: `what` happened.
    #[must_use]
    pub fn new(kind: EventKind, what: impl Into<String>) -> Self {
        Self {
            kind,
            what: what.into(),
            agent: None,
            detail: Value::Null,
        }
    }

    /// About this agent.
    #[must_use]
    pub fn agent(mut self, agent: impl Into<String>) -> Self {
        self.agent = Some(agent.into());
        self
    }

    /// With this detail.
    #[must_use]
    pub fn detail(mut self, detail: Value) -> Self {
        self.detail = detail;
        self
    }
}

/// What a subscriber receives.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "kebab-case")]
pub enum Received {
    /// An event of a kind it asked for.
    Event {
        /// The event.
        event: BusEvent,
    },
    /// It fell behind: this many events were dropped for it.
    Lagged {
        /// How many.
        missed: u64,
    },
}

/// The bus. Cheap to clone; every clone is the same bus.
#[derive(Clone, Debug)]
pub struct EventBus {
    tx: broadcast::Sender<BusEvent>,
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

impl EventBus {
    /// A bus nobody listens to yet.
    #[must_use]
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(CAPACITY);
        Self { tx }
    }

    /// Tell every subscriber. Never waits, whoever is behind.
    pub fn publish(&self, event: BusEvent) {
        let _ = self.tx.send(event);
    }

    /// Everything of these kinds from now on; empty `kinds` means all.
    #[must_use]
    pub fn subscribe(&self, kinds: &[EventKind]) -> Subscription {
        Subscription {
            rx: self.tx.subscribe(),
            kinds: if kinds.is_empty() {
                EventKind::ALL.to_vec()
            } else {
                kinds.to_vec()
            },
        }
    }

    /// How many subscriptions are open.
    #[must_use]
    pub fn subscribers(&self) -> usize {
        self.tx.receiver_count()
    }
}

/// One subscriber's view of the bus. Dropping it unsubscribes.
#[derive(Debug)]
pub struct Subscription {
    rx: broadcast::Receiver<BusEvent>,
    kinds: Vec<EventKind>,
}

impl Subscription {
    /// The next event of a kind it asked for, or that it lagged; `None` once
    /// the bus is gone.
    pub async fn next(&mut self) -> Option<Received> {
        loop {
            match self.rx.recv().await {
                Ok(e) if self.kinds.contains(&e.kind) => return Some(Received::Event { event: e }),
                Ok(_) => {}
                Err(broadcast::error::RecvError::Lagged(missed)) => {
                    return Some(Received::Lagged { missed });
                }
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    }

    /// The next one already waiting, without waiting for one.
    pub fn try_next(&mut self) -> Option<Received> {
        loop {
            match self.rx.try_recv() {
                Ok(e) if self.kinds.contains(&e.kind) => return Some(Received::Event { event: e }),
                Ok(_) => {}
                Err(broadcast::error::TryRecvError::Lagged(missed)) => {
                    return Some(Received::Lagged { missed });
                }
                Err(_) => return None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_subscriber_gets_the_kinds_it_asked_for_in_order() {
        let bus = EventBus::new();
        let mut agents = bus.subscribe(&[EventKind::Agent, EventKind::Message]);
        bus.publish(BusEvent::new(EventKind::Agent, "spawned").agent("sub-1"));
        bus.publish(BusEvent::new(EventKind::Lock, "locked"));
        bus.publish(BusEvent::new(EventKind::Message, "sent").detail(json!({ "to": "main" })));
        bus.publish(BusEvent::new(EventKind::Run, "ended"));
        let got: Vec<String> = std::iter::from_fn(|| agents.try_next())
            .map(|r| match r {
                Received::Event { event } => event.what,
                Received::Lagged { missed } => format!("lagged {missed}"),
            })
            .collect();
        assert_eq!(got, ["spawned", "sent"]);
    }

    #[test]
    fn a_slow_subscriber_lags_and_says_how_much_while_publishing_never_waits() {
        let bus = EventBus::new();
        let mut slow = bus.subscribe(&[]);
        for i in 0..(CAPACITY + 10) {
            bus.publish(BusEvent::new(EventKind::Agent, format!("e{i}")));
        }
        assert_eq!(slow.try_next(), Some(Received::Lagged { missed: 10 }));
        match slow.try_next() {
            Some(Received::Event { event }) => {
                assert_eq!(event.what, "e10", "carries on from the oldest kept")
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn dropping_a_subscription_unsubscribes() {
        let bus = EventBus::new();
        let s = bus.subscribe(&[EventKind::Run]);
        assert_eq!(bus.subscribers(), 1);
        drop(s);
        assert_eq!(bus.subscribers(), 0);
    }

    #[test]
    fn kinds_have_wire_words_and_a_bad_one_names_the_rest() {
        assert_eq!(EventKind::parse("wait"), Ok(EventKind::Wait));
        let e = EventKind::parse("nope").unwrap_err();
        assert!(
            e.contains("run, agent, message, wait, lock, state, session, turn, tool, context"),
            "{e}"
        );
        assert_eq!(EventKind::parse("turn"), Ok(EventKind::Turn));
        assert_eq!(
            serde_json::to_value(EventKind::Context).unwrap(),
            json!("context")
        );
        let wire = serde_json::to_value(Received::Lagged { missed: 3 }).unwrap();
        assert_eq!(wire, json!({ "t": "lagged", "missed": 3 }));
    }
}
