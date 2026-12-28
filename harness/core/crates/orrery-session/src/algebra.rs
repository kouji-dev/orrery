//! `materialise`: rows in, messages out.
//!
//! Pure and synchronous, and therefore testable without a database. The backend
//! hands it rows; it hands back messages. Nothing here touches a connection, a
//! lock or a clock.
//!
//! # Order of operations, and why it is this one
//!
//! 1. **Oldest first, never reordered.** Provider prompt caching keys on a
//!    prefix; reordering history invalidates every cache in the session.
//! 2. **The highest watermark wins.** Rows at or below it are replaced by the
//!    [`Summary`](crate::turn::TurnKind::Summary) that covers them — replaced
//!    in the *view*, not in the store. The rows are still there.
//! 3. **Elision takes from the middle.** Never the head, because the head is
//!    the cached prefix, and never the most recent turn, because dropping what
//!    the model just did is how a loop starts. Only when the most recent turn
//!    alone still will not fit does the head yield too.

use std::collections::HashMap;
use std::sync::Arc;

use orrery_proto::{
    BranchId, CallId, ContentBlock, Message, MessageRole, Seq, TokenBudget, TurnId,
};

use crate::turn::{TurnKind, TurnRow};

/// How many tokens a slice of messages will cost.
///
/// An argument to `materialise` rather than a field on the store: the store
/// must not know which provider is bound, and the same branch materialises
/// differently for two models. The real implementations are plan 03's.
pub trait TokenCounter: Send + Sync {
    /// Count them.
    fn count(&self, messages: &[Message]) -> u64;
    /// True when a slice counts as the sum of its messages counted alone,
    /// which lets eliding subtract instead of recounting.
    fn additive(&self) -> bool {
        false
    }
    /// For an additive counter, a key that promises any counter giving the same
    /// key counts a message the same, so a backend may keep each message's
    /// count between calls. `None` keeps nothing.
    fn cache_key(&self) -> Option<u64> {
        None
    }
}

impl<T: TokenCounter + ?Sized> TokenCounter for &T {
    fn count(&self, messages: &[Message]) -> u64 {
        (**self).count(messages)
    }
    fn additive(&self) -> bool {
        (**self).additive()
    }
    fn cache_key(&self) -> Option<u64> {
        (**self).cache_key()
    }
}

/// Characters over four. A crude counter, good enough for tests and for a
/// provider that reports no tokeniser at all.
#[derive(Copy, Clone, Debug, Default)]
pub struct CharsOverFour;

impl TokenCounter for CharsOverFour {
    fn count(&self, messages: &[Message]) -> u64 {
        let chars: usize = messages
            .iter()
            .flat_map(|m| m.content.iter())
            .map(|b| match b {
                ContentBlock::Text { text } | ContentBlock::Thinking { text } => {
                    text.chars().count()
                }
                ContentBlock::Image { data, .. } => data.len(),
                ContentBlock::ToolUse { input, .. } => input.to_string().chars().count(),
                ContentBlock::ToolResult { outcome, .. } => serde_json::to_string(outcome)
                    .map(|s| s.chars().count())
                    .unwrap_or(0),
                _ => 0,
            })
            .sum();
        (chars / 4) as u64
    }
}

/// The messages, and what it cost to get them down to size.
#[derive(Clone, Debug, PartialEq)]
pub struct Materialised {
    /// Oldest first.
    pub messages: Vec<Message>,
    /// What the counter made of them.
    pub tokens_estimated: u64,
    /// What the budget cut. Exposed because the caller may want to
    /// [`compact`](crate::SessionStore::compact) instead of eliding again next
    /// turn — that is plan 05's compaction trigger.
    pub elided: Vec<TurnId>,
    /// The compaction this view sits on, if any.
    pub watermark: Option<Seq>,
}

/// Walk the rows, apply the watermark, fit the budget.
///
/// `rows` is one branch's ancestry, oldest first, and is read in the order given:
/// a fork stored by an older version numbers its own rows from 1 again, so a sort
/// would mix them with its parent's. `watermark` is its [`effective_mark`].
#[must_use]
pub fn materialise(
    rows: &[TurnRow],
    watermark: Option<Seq>,
    budget: TokenBudget,
    counter: &dyn TokenCounter,
) -> Materialised {
    materialise_refs(rows.iter().collect(), watermark, budget, counter)
}

/// [`materialise`] over borrowed rows, for a backend that holds them already.
#[must_use]
pub fn materialise_refs(
    ordered: Vec<&TurnRow>,
    watermark: Option<Seq>,
    budget: TokenBudget,
    counter: &dyn TokenCounter,
) -> Materialised {
    // The view is dropped at the end of the statement, so the messages leave it uncopied.
    let fitted = View::new(ordered, watermark, counter).fit(budget, counter);
    fitted.into()
}

/// The mark a branch's view sits on: `own`, the highest it compacted to, or with
/// none, the highest a summary in its ancestry covers.
///
/// `rows` is `branch`'s ancestry, oldest first. Read from the rows because a
/// store may keep only the newest summary of a mark, which can come after the
/// fork. The ancestry counts only as far up as the numbers go down: a fork stored
/// by an older version starts again at 1, and its rows could fall below a mark
/// from above it.
#[must_use]
pub fn effective_mark<'r>(
    rows: impl IntoIterator<Item = &'r TurnRow, IntoIter: DoubleEndedIterator>,
    branch: BranchId,
    own: Option<Seq>,
) -> Option<Seq> {
    if own.is_some() {
        return own;
    }
    let mut mark = None;
    let mut below: Option<Seq> = None;
    for row in rows.into_iter().rev() {
        if below.is_some_and(|b| b <= row.seq) {
            break;
        }
        below = Some(row.seq);
        if let TurnKind::Summary { covers, .. } = &row.kind
            && row.branch != branch
        {
            mark = mark.max(Some(covers.1));
        }
    }
    mark
}

/// [`Materialised`], its messages shared with the [`View`] they came from.
#[derive(Clone, Debug, PartialEq)]
pub struct Fitted {
    /// Oldest first.
    pub messages: Arc<Vec<Message>>,
    /// What the counter made of them.
    pub tokens_estimated: u64,
    /// What the budget cut.
    pub elided: Vec<TurnId>,
    /// The compaction this view sits on, if any.
    pub watermark: Option<Seq>,
}

impl From<Fitted> for Materialised {
    fn from(f: Fitted) -> Self {
        Self {
            messages: Arc::unwrap_or_clone(f.messages),
            tokens_estimated: f.tokens_estimated,
            elided: f.elided,
            watermark: f.watermark,
        }
    }
}

/// A branch's view before the budget: the rows past the watermark, each
/// rendered once, in the order [`in_pairs`] puts them. A backend keeps one per
/// branch and [`extend`](View::extend)s it with the rows written since, so a
/// pass renders and counts only what is new.
#[derive(Clone, Debug, Default)]
pub struct View {
    messages: Arc<Vec<Message>>,
    ids: Vec<TurnId>,
    /// Whether each message is a tool result, for `slot`.
    results: Vec<bool>,
    /// Where the last assistant message asking each call sits.
    asked_at: HashMap<CallId, usize>,
    /// Each message's count, kept while `counted_by` names the counter.
    counts: Vec<u64>,
    total: u64,
    counted_by: Option<u64>,
    /// The seq of the last row read, kept or not: a row below it was not written after it.
    last: Option<Seq>,
    watermark: Option<Seq>,
}

impl View {
    /// Build from one branch's ancestry, oldest first and kept in that order,
    /// under `watermark`, its [`effective_mark`].
    #[must_use]
    pub fn new(rows: Vec<&TurnRow>, watermark: Option<Seq>, counter: &dyn TokenCounter) -> Self {
        let mut view = Self {
            last: rows.last().map(|r| r.seq),
            watermark,
            ..Self::default()
        };
        view.count_with(counter);

        // 2 - the watermark. A summary that covers the elided prefix is hoisted to
        // the head; everything at or below the watermark goes.
        let mut head: Vec<&TurnRow> = Vec::new();
        let mut tail: Vec<&TurnRow> = Vec::new();
        match watermark {
            None => tail = rows,
            Some(mark) => {
                for row in rows {
                    match &row.kind {
                        // The summary this watermark points at stands in for the
                        // prefix, so it is hoisted to the head.
                        TurnKind::Summary { covers, .. } if covers.1 == mark => head.push(row),
                        // A summary from an earlier, superseded compaction. Still a
                        // row in the store; just not in this view.
                        TurnKind::Summary { covers, .. } if covers.1 < mark => {}
                        _ if row.seq <= mark => {}
                        _ => tail.push(row),
                    }
                }
            }
        }
        for row in head.into_iter().chain(tail) {
            view.place(row, counter);
        }
        view
    }

    /// The watermark this view was built under.
    #[must_use]
    pub fn watermark(&self) -> Option<Seq> {
        self.watermark
    }

    /// Add rows written after the ones this view was built from, oldest first.
    /// `false` when one cannot simply be added (a summary, or a row numbered
    /// below the last one read): the view is then part-changed, to be built again.
    pub fn extend<'r>(
        &mut self,
        rows: impl IntoIterator<Item = &'r TurnRow>,
        counter: &dyn TokenCounter,
    ) -> bool {
        self.count_with(counter);
        for row in rows {
            if matches!(row.kind, TurnKind::Summary { .. })
                || self.last.is_some_and(|l| row.seq < l)
            {
                return false;
            }
            self.last = Some(row.seq);
            if self.watermark.is_none_or(|m| row.seq > m) {
                self.place(row, counter);
            }
        }
        true
    }

    /// One row rendered where [`in_pairs`] puts it, and counted when counts are kept.
    fn place(&mut self, row: &TurnRow, counter: &dyn TokenCounter) {
        let results = &self.results;
        let at = slot(&mut self.asked_at, results.len(), |i| results[i], row);
        let message = render(row);
        if self.counted_by.is_some() {
            let n = counter.count(std::slice::from_ref(&message));
            self.counts.insert(at, n);
            self.total = self.total.saturating_add(n);
        }
        Arc::make_mut(&mut self.messages).insert(at, message);
        self.ids.insert(at, row.id);
        self.results
            .insert(at, matches!(row.kind, TurnKind::ToolResult { .. }));
    }

    /// Keep each message's count for `counter` when it allows that, and only for it.
    fn count_with(&mut self, counter: &dyn TokenCounter) {
        let key = if counter.additive() {
            counter.cache_key()
        } else {
            None
        };
        if key == self.counted_by {
            return;
        }
        self.counted_by = key;
        self.counts = if key.is_some() {
            self.messages
                .iter()
                .map(|m| counter.count(std::slice::from_ref(m)))
                .collect()
        } else {
            Vec::new()
        };
        self.total = self.counts.iter().fold(0u64, |a, n| a.saturating_add(*n));
    }

    /// 3 - fit the budget. The messages are shared, not copied, when nothing is cut.
    pub fn fit(&mut self, budget: TokenBudget, counter: &dyn TokenCounter) -> Fitted {
        self.count_with(counter);
        let available = budget.available();
        // Each message counted once when the counter allows it; otherwise the kept
        // slice is recounted after each cut.
        let fresh: Vec<u64>;
        let (each, total): (Option<&[u64]>, u64) = if self.counted_by.is_some() {
            (Some(self.counts.as_slice()), self.total)
        } else if counter.additive() {
            fresh = self
                .messages
                .iter()
                .map(|m| counter.count(std::slice::from_ref(m)))
                .collect();
            let total = fresh.iter().fold(0u64, |a, n| a.saturating_add(*n));
            (Some(fresh.as_slice()), total)
        } else {
            (None, counter.count(&self.messages))
        };
        let n = self.messages.len();
        if total <= available || n == 0 {
            return Fitted {
                messages: Arc::clone(&self.messages),
                tokens_estimated: total,
                elided: Vec::new(),
                watermark: self.watermark,
            };
        }
        let last = n - 1;
        let mut elided: Vec<TurnId> = Vec::new();
        let mut tokens = total;
        let messages = match each {
            Some(each) => {
                // The middle, oldest first; then the head, only if something follows it.
                let mut i = 1;
                while tokens > available && i < last {
                    elided.push(self.ids[i]);
                    tokens = tokens.saturating_sub(each[i]);
                    i += 1;
                }
                let cut_head = tokens > available && last > 0;
                let mut kept = Vec::with_capacity(n + 1 - i);
                if cut_head {
                    elided.push(self.ids[0]);
                    tokens = tokens.saturating_sub(each[0]);
                } else {
                    kept.push(self.messages[0].clone());
                }
                kept.extend(self.messages[i..].iter().cloned());
                kept
            }
            None => {
                let mut kept = (*self.messages).clone();
                // Turn `i` is always the kept message at 1.
                let mut i = 1;
                while tokens > available && i < last {
                    kept.remove(1);
                    elided.push(self.ids[i]);
                    tokens = counter.count(&kept);
                    i += 1;
                }
                if tokens > available && last > 0 {
                    kept.remove(0);
                    elided.push(self.ids[0]);
                    tokens = counter.count(&kept);
                }
                kept
            }
        };
        elided.sort_unstable();
        Fitted {
            messages: Arc::new(messages),
            tokens_estimated: tokens,
            elided,
            watermark: self.watermark,
        }
    }
}

/// Where [`in_pairs`] puts `row` among `len` placed rows, `result(i)` saying
/// whether the one at `i` is a tool result. Keeps `asked_at` up to date.
fn slot(
    asked_at: &mut HashMap<CallId, usize>,
    len: usize,
    result: impl Fn(usize) -> bool,
    row: &TurnRow,
) -> usize {
    let call = match &row.kind {
        TurnKind::Assistant { content, .. } => {
            for block in content {
                if let ContentBlock::ToolUse { call, .. } = block {
                    asked_at.insert(*call, len);
                }
            }
            return len;
        }
        TurnKind::ToolResult { call, .. } => call,
        _ => return len,
    };
    let Some(&asked) = asked_at.get(call) else {
        return len;
    };
    let mut at = asked + 1;
    while at < len && result(at) {
        at += 1;
    }
    if at < len {
        // A late result moves every later row down one.
        for i in asked_at.values_mut().filter(|i| **i >= at) {
            *i += 1;
        }
    }
    at
}

/// `rows` with each tool result moved up to sit right after its call, behind
/// the call's other results. A result saved late (a session repaired on resume
/// after more turns were written) otherwise follows a later message, and the
/// provider refuses the request. Rows already in order are left as they are.
#[must_use]
pub fn in_pairs(rows: Vec<&TurnRow>) -> Vec<&TurnRow> {
    let mut out: Vec<&TurnRow> = Vec::with_capacity(rows.len());
    let mut asked_at: HashMap<CallId, usize> = HashMap::new();
    for row in rows {
        let at = slot(
            &mut asked_at,
            out.len(),
            |i| matches!(out[i].kind, TurnKind::ToolResult { .. }),
            row,
        );
        out.insert(at, row);
    }
    out
}

/// The end of a materialised view: enough to tell whether rows written after
/// it go at its end, where [`in_pairs`] would put them, so a caller holding the
/// view's messages can append instead of materialising again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Appended {
    /// The calls the last assistant message asked.
    open: Vec<CallId>,
    /// Whether everything after that message is a tool result.
    only_results: bool,
}

impl Appended {
    /// The end of `messages`, a view [`materialise`] built.
    #[must_use]
    pub fn of(messages: &[Message]) -> Self {
        let is_result =
            |m: &Message| matches!(m.content.as_slice(), [ContentBlock::ToolResult { .. }]);
        let mut only_results = true;
        for m in messages.iter().rev() {
            if m.role == MessageRole::Assistant {
                return Self {
                    open: calls_of(&m.content),
                    only_results,
                };
            }
            only_results &= is_result(m);
        }
        Self::default()
    }

    /// The messages for `rows`, written after the view in order, when each
    /// goes at its end; `None` when one would not (a summary, a result that
    /// belongs further up), and the view must be built again.
    pub fn render(&mut self, rows: &[TurnRow]) -> Option<Vec<Message>> {
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            match &row.kind {
                TurnKind::Summary { .. } => return None,
                TurnKind::Assistant { content, .. } => {
                    self.open = calls_of(content);
                    self.only_results = true;
                }
                // Anything else is placed by `slot` at the end only when its
                // call was asked by the last assistant message, with only
                // results since; a call asked further up is not known here.
                TurnKind::ToolResult { call, .. } => {
                    if !(self.only_results && self.open.contains(call)) {
                        return None;
                    }
                }
                _ => self.only_results = false,
            }
            out.push(render(row));
        }
        Some(out)
    }
}

fn calls_of(content: &[ContentBlock]) -> Vec<CallId> {
    content
        .iter()
        .filter_map(|b| match b {
            ContentBlock::ToolUse { call, .. } => Some(*call),
            _ => None,
        })
        .collect()
}

/// One row, one message. Kept one-to-one so that eliding a turn elides exactly
/// one message and the caller's `elided` list means what it says.
fn render(row: &TurnRow) -> Message {
    match &row.kind {
        TurnKind::User { input, .. } => {
            let mut content = vec![ContentBlock::Text {
                text: input.text.clone(),
            }];
            content.extend(input.attachments.iter().cloned());
            Message {
                role: MessageRole::User,
                content,
            }
        }
        TurnKind::Assistant { content, .. } => Message {
            role: MessageRole::Assistant,
            content: content.clone(),
        },
        TurnKind::ToolResult { call, outcome, .. } => Message {
            role: MessageRole::User,
            content: vec![ContentBlock::ToolResult {
                call: *call,
                outcome: outcome.clone(),
            }],
        },
        // A join reads back to the model as prose, because the child's own
        // turns are on the child's branch and the parent never saw them.
        TurnKind::BranchResult { child, outcome } => Message {
            role: MessageRole::User,
            content: vec![ContentBlock::Text {
                text: format!("[branch {child} {}] {}", outcome.tag(), describe(outcome)),
            }],
        },
        // A summary stands in the conversation where the turns it covers stood,
        // so it is a conversational message and not a second system prompt:
        // assembling the system prompt is plan 05's job, not the store's.
        TurnKind::Summary { text, .. } => Message {
            role: MessageRole::User,
            content: vec![ContentBlock::Text { text: text.clone() }],
        },
        TurnKind::Recalled { provider, entries } => Message {
            role: MessageRole::User,
            content: vec![ContentBlock::Text {
                text: entries
                    .iter()
                    .map(|e| format!("[{provider}:{}] {}", e.key, e.text))
                    .collect::<Vec<_>>()
                    .join("\n"),
            }],
        },
        TurnKind::ExtMessage { ext, text } => Message {
            role: MessageRole::User,
            content: vec![ContentBlock::Text {
                text: format!("[ext:{ext}] {text}"),
            }],
        },
        TurnKind::Instruction { text, .. } => Message {
            role: MessageRole::System,
            content: vec![ContentBlock::Text { text: text.clone() }],
        },
    }
}

fn describe(outcome: &crate::turn::BranchOutcome) -> String {
    use crate::turn::BranchOutcome::{Cancelled, Completed, Failed};
    match outcome {
        Completed { summary } => summary.clone(),
        Failed { code, message } => format!("{code}: {message}"),
        Cancelled { reason } => format!("cancelled ({reason:?})"),
    }
}

#[cfg(test)]
mod tests {
    use orrery_proto::{BranchId, UserInput};

    use super::*;

    /// Bytes over four plus three a message: a counter that adds up, flagged or not.
    struct PerMessage(bool);

    impl TokenCounter for PerMessage {
        fn count(&self, messages: &[Message]) -> u64 {
            messages
                .iter()
                .map(|m| CharsOverFour.count(std::slice::from_ref(m)) + 3)
                .sum()
        }
        fn additive(&self) -> bool {
            self.0
        }
        fn cache_key(&self) -> Option<u64> {
            self.0.then_some(7)
        }
    }

    /// A view extended row by row is the view built at once: a late result,
    /// two calls in one message, with and without a watermark, at every budget,
    /// with counts kept and recounted.
    #[test]
    fn an_extended_view_is_the_view_built_at_once() {
        let branch = BranchId::new();
        let calls: Vec<CallId> = (0..4).map(|_| CallId::new()).collect();
        let ask = |ids: &[CallId]| TurnKind::Assistant {
            by: orrery_proto::Origin::Main,
            content: ids
                .iter()
                .map(|c| ContentBlock::ToolUse {
                    call: *c,
                    name: "t.read".into(),
                    input: serde_json::json!({ "path": "a long enough path to count" }),
                })
                .collect(),
            usage: orrery_proto::Usage::default(),
        };
        let result = |c: CallId| TurnKind::ToolResult {
            call: c,
            r#ref: "t.read".parse().expect("a tool ref"),
            outcome: orrery_proto::Outcome::ok(),
        };
        let say = |t: &str| TurnKind::User {
            by: orrery_proto::Origin::Person,
            input: UserInput::text(t.repeat(20)),
        };
        let kinds = vec![
            say("go "),
            ask(&calls[0..2]),
            result(calls[0]),
            say("more "),
            result(calls[1]),
            ask(&calls[2..3]),
            result(calls[2]),
            say("again "),
            ask(&calls[3..4]),
            result(calls[3]),
        ];
        let rows: Vec<TurnRow> = kinds
            .into_iter()
            .enumerate()
            .map(|(i, kind)| TurnRow {
                id: TurnId::new(),
                branch,
                seq: Seq(i as u64 + 1),
                kind,
                created_at: 0,
            })
            .collect();
        for counter in [PerMessage(true), PerMessage(false)] {
            for mark in [None, Some(Seq(2))] {
                for max in [u64::MAX, 80, 30, 1] {
                    let budget = TokenBudget { max, reserve: 0 };
                    let whole = materialise(&rows, mark, budget, &counter);
                    let mut view = View::new(rows[..1].iter().collect(), mark, &counter);
                    for row in &rows[1..] {
                        assert!(view.extend([row], &counter));
                    }
                    assert_eq!(
                        Materialised::from(view.fit(budget, &counter)),
                        whole,
                        "additive {}, mark {mark:?}, budget {max}",
                        counter.0
                    );
                }
            }
        }
    }

    /// Rows appended after a view, where `Appended` says they go at its end,
    /// give the view built at once; a late result is refused, never misplaced.
    #[test]
    fn appended_rows_are_the_view_built_at_once_or_refused() {
        let branch = BranchId::new();
        let calls: Vec<CallId> = (0..3).map(|_| CallId::new()).collect();
        let ask = |ids: &[CallId]| TurnKind::Assistant {
            by: orrery_proto::Origin::Main,
            content: ids
                .iter()
                .map(|c| ContentBlock::ToolUse {
                    call: *c,
                    name: "t.read".into(),
                    input: serde_json::json!({ "path": "a" }),
                })
                .collect(),
            usage: orrery_proto::Usage::default(),
        };
        let result = |c: CallId| TurnKind::ToolResult {
            call: c,
            r#ref: "t.read".parse().expect("a tool ref"),
            outcome: orrery_proto::Outcome::ok(),
        };
        let say = |t: &str| TurnKind::User {
            by: orrery_proto::Origin::Person,
            input: UserInput::text(t),
        };
        let row = |i: usize, kind| TurnRow {
            id: TurnId::new(),
            branch,
            seq: Seq(i as u64 + 1),
            kind,
            created_at: 0,
        };
        let in_order: Vec<TurnRow> = [
            say("go"),
            ask(&calls[0..2]),
            result(calls[0]),
            result(calls[1]),
            say("more"),
            ask(&calls[2..3]),
            result(calls[2]),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, k)| row(i, k))
        .collect();
        let all = TokenBudget {
            max: u64::MAX,
            reserve: 0,
        };
        for at in 0..=in_order.len() {
            let head = materialise(&in_order[..at], None, all, &CharsOverFour).messages;
            let mut messages = head.clone();
            let added = Appended::of(&head)
                .render(&in_order[at..])
                .unwrap_or_else(|| panic!("in order from {at}: appended"));
            messages.extend(added);
            let whole = materialise(&in_order, None, all, &CharsOverFour).messages;
            assert_eq!(messages, whole, "from {at}");
        }

        // A result that belongs above a later message is refused.
        let kinds = [
            say("go"),
            ask(&calls[0..1]),
            say("meanwhile"),
            result(calls[0]),
        ];
        let late: Vec<TurnRow> = kinds
            .into_iter()
            .enumerate()
            .map(|(i, k)| row(i, k))
            .collect();
        let head = materialise(&late[..3], None, all, &CharsOverFour).messages;
        assert!(Appended::of(&head).render(&late[3..]).is_none());
    }

    /// Subtracting while eliding gives what recounting gave: same messages, same
    /// estimate, same elided turns, at every budget from roomy to too small.
    #[test]
    fn eliding_by_subtraction_matches_recounting() {
        let branch = BranchId::new();
        let rows: Vec<TurnRow> = (1..=12u64)
            .map(|i| TurnRow {
                id: TurnId::new(),
                branch,
                seq: Seq(i),
                kind: TurnKind::User {
                    by: orrery_proto::Origin::Person,
                    input: UserInput::text("word ".repeat(i as usize * 3)),
                },
                created_at: 0,
            })
            .collect();
        for max in [u64::MAX, 400, 120, 60, 20, 1] {
            let budget = TokenBudget { max, reserve: 0 };
            let fast = materialise(&rows, None, budget, &PerMessage(true));
            let slow = materialise(&rows, None, budget, &PerMessage(false));
            assert_eq!(fast, slow, "budget {max}");
            assert_eq!(
                fast.tokens_estimated,
                PerMessage(false).count(&fast.messages)
            );
        }
    }

    /// The scan `in_pairs` replaced: the last assistant asking the call, by search.
    fn in_pairs_by_search(rows: Vec<&TurnRow>) -> Vec<&TurnRow> {
        let mut out: Vec<&TurnRow> = Vec::with_capacity(rows.len());
        for row in rows {
            let TurnKind::ToolResult { call, .. } = &row.kind else {
                out.push(row);
                continue;
            };
            let asked = out.iter().rposition(|r| match &r.kind {
                TurnKind::Assistant { content, .. } => content
                    .iter()
                    .any(|b| matches!(b, ContentBlock::ToolUse { call: c, .. } if c == call)),
                _ => false,
            });
            let Some(asked) = asked else {
                out.push(row);
                continue;
            };
            let mut at = asked + 1;
            while at < out.len() && matches!(out[at].kind, TurnKind::ToolResult { .. }) {
                at += 1;
            }
            out.insert(at, row);
        }
        out
    }

    /// The indexed `in_pairs` orders rows as the search did: in order, late
    /// results, a result with no call, two calls in one message, a call asked twice.
    #[test]
    fn in_pairs_by_index_matches_the_search() {
        let branch = BranchId::new();
        let calls: Vec<CallId> = (0..6).map(|_| CallId::new()).collect();
        let mut seq = 0;
        let mut row = |kind: TurnKind| {
            seq += 1;
            TurnRow {
                id: TurnId::new(),
                branch,
                seq: Seq(seq),
                kind,
                created_at: 0,
            }
        };
        let ask = |ids: &[CallId]| TurnKind::Assistant {
            by: orrery_proto::Origin::Main,
            content: ids
                .iter()
                .map(|c| ContentBlock::ToolUse {
                    call: *c,
                    name: "t.read".into(),
                    input: serde_json::json!({}),
                })
                .collect(),
            usage: orrery_proto::Usage::default(),
        };
        let result = |c: CallId| TurnKind::ToolResult {
            call: c,
            r#ref: "t.read".parse().expect("a tool ref"),
            outcome: orrery_proto::Outcome::ok(),
        };
        let say = |t: &str| TurnKind::User {
            by: orrery_proto::Origin::Person,
            input: UserInput::text(t),
        };
        let rows = vec![
            row(say("go")),
            row(ask(&calls[0..2])),
            row(result(calls[0])),
            row(ask(&calls[2..3])),
            row(result(calls[2])),
            row(say("more")),
            row(result(calls[1])),
            row(result(CallId::new())),
            row(ask(&calls[3..4])),
            row(ask(&calls[3..5])),
            row(say("again")),
            row(result(calls[3])),
            row(result(calls[4])),
            row(ask(&calls[5..6])),
            row(result(calls[5])),
        ];
        let ids = |v: Vec<&TurnRow>| v.iter().map(|r| r.id).collect::<Vec<_>>();
        assert_eq!(
            ids(in_pairs(rows.iter().collect())),
            ids(in_pairs_by_search(rows.iter().collect()))
        );
    }
}
