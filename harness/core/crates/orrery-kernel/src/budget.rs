//! The ceilings the kernel enforces rather than trusts.
//!
//! Four of them — turns, tokens, wall clock, money — checked **before each
//! pass** and **before each tool dispatch**, which are the two places where a
//! turn is about to become more expensive than it already is.
//!
//! # Running out is a value
//!
//! [`check`](TurnBudget::check) answers `Option<BudgetKind>` and the loop turns
//! that into [`TurnOutcome::StoppedByBudget`](crate::TurnOutcome). There is no
//! error path, and `tests/budget.rs` asserts the absence of a budget variant on
//! [`KernelError`](crate::KernelError): a ceiling is the system working, and a
//! caller should not have to catch it.
//!
//! # Zero means unmetered
//!
//! Every field of [`Budget`] is a plain number, so `Budget::default()` is all
//! zeros. Reading zero as "stop immediately" would make the default budget stop
//! every turn before it began, so zero is **no limit** — spelled out here
//! because it is the kind of convention that is otherwise discovered.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use orrery_proto::{Budget, BudgetKind, Usage};

/// One capped agent's money and tokens, shared with every agent under it
/// (decisions 0011 §1, 0029 §2): each pass in the tree charges every ledger
/// above it, and a run stops once any of them is spent. Zero is no cap.
#[derive(Debug, Default)]
pub struct Ledger {
    max_tokens: u64,
    max_micro_usd: u64,
    tokens: AtomicU64,
    micro_usd: AtomicU64,
}

impl Ledger {
    /// A ledger for `budget`'s token and money caps; `None` when it has
    /// neither, since an uncapped agent shares nothing.
    #[must_use]
    pub fn of(budget: &Budget) -> Option<Arc<Self>> {
        let max_micro_usd = budget.max_micro_usd.unwrap_or(0);
        (budget.max_tokens > 0 || max_micro_usd > 0).then(|| {
            Arc::new(Self {
                max_tokens: budget.max_tokens,
                max_micro_usd,
                ..Self::default()
            })
        })
    }

    /// Add what a pass cost (already priced, when it could be).
    pub fn charge(&self, usage: &Usage) {
        self.tokens
            .fetch_add(usage.total_tokens(), Ordering::Relaxed);
        if let Some(m) = usage.micro_usd {
            self.micro_usd.fetch_add(m, Ordering::Relaxed);
        }
    }

    /// Which cap is spent, if one is.
    #[must_use]
    pub fn spent(&self) -> Option<BudgetKind> {
        if self.max_tokens > 0 && self.tokens.load(Ordering::Relaxed) >= self.max_tokens {
            return Some(BudgetKind::Tokens);
        }
        if self.max_micro_usd > 0 && self.micro_usd.load(Ordering::Relaxed) >= self.max_micro_usd {
            return Some(BudgetKind::Usd);
        }
        None
    }

    /// Tokens left; `None` when tokens are not capped.
    #[must_use]
    pub fn tokens_left(&self) -> Option<u64> {
        (self.max_tokens > 0).then(|| {
            self.max_tokens
                .saturating_sub(self.tokens.load(Ordering::Relaxed))
        })
    }

    /// Micro-USD left; `None` when money is not capped.
    #[must_use]
    pub fn micro_usd_left(&self) -> Option<u64> {
        (self.max_micro_usd > 0).then(|| {
            self.max_micro_usd
                .saturating_sub(self.micro_usd.load(Ordering::Relaxed))
        })
    }
}

tokio::task_local! {
    /// The ledgers one agent's run charges: its own and every capped
    /// ancestor's. Scoped to that run's task.
    static LEDGERS: Vec<Arc<Ledger>>;
}

/// Run `f` charging `ledgers` as well as its own budget.
pub async fn with_ledgers<F: std::future::Future>(ledgers: Vec<Arc<Ledger>>, f: F) -> F::Output {
    if ledgers.is_empty() {
        f.await
    } else {
        LEDGERS.scope(ledgers, f).await
    }
}

/// What a model's tokens cost.
///
/// Filled from two places (decision 0019): the price sheet of the provider in
/// use, then `[prices.<model>]` tables in configuration laid **over** it
/// (`orrery_harness::price_table` reads the keys). The kernel knows nothing
/// about either: it is handed a table, and prices with it.
///
/// A model **nobody priced** stays unpriced, and `micro_usd` stays `None`,
/// which makes a `maxUsd` ceiling **inert** rather than wrong — a budget that
/// silently priced everything at zero would report "under budget" for a
/// session that spent a hundred dollars.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PriceTable {
    entries: Vec<Price>,
}

/// One model's price, in micro-USD per million tokens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Price {
    /// A model id, or a prefix ending in `*`.
    pub pattern: String,
    /// Per million tokens sent.
    pub input: u64,
    /// Per million tokens received.
    pub output: u64,
    /// Per million tokens served from the provider's prompt cache; `None`
    /// prices them as input.
    pub cached: Option<u64>,
    /// The rates for a request whose prompt is longer than `over` tokens:
    /// `(over, input, output, cached)`.
    pub long: Option<(u64, u64, u64, Option<u64>)>,
}

impl Price {
    /// What this usage cost at this price. `usage` is one request's: a long
    /// prompt is told by its own `input_tokens`.
    #[must_use]
    pub fn micro_usd(&self, usage: &Usage) -> u64 {
        let cost = |tokens: u64, per_million: u64| {
            u64::try_from(u128::from(tokens) * u128::from(per_million) / 1_000_000)
                .unwrap_or(u64::MAX)
        };
        let (input, output, cached_rate) = match self.long {
            Some((over, input, output, cached)) if usage.input_tokens > over => {
                (input, output, cached)
            }
            _ => (self.input, self.output, self.cached),
        };
        // Cache hits are already counted in `input_tokens` (the `Usage`
        // contract): the rest is billed at the input price.
        let cached = usage.cache_hits.min(usage.input_tokens);
        cost(usage.input_tokens - cached, input)
            .saturating_add(cost(cached, cached_rate.unwrap_or(input)))
            .saturating_add(cost(usage.output_tokens, output))
    }

    fn matches(&self, model: &str) -> Option<usize> {
        match self.pattern.strip_suffix('*') {
            Some(prefix) => model.starts_with(prefix).then_some(prefix.len()),
            None => (self.pattern == model).then_some(usize::MAX),
        }
    }
}

impl PriceTable {
    /// A table that prices nothing.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Price one model, in micro-USD per million tokens in and out.
    #[must_use]
    pub fn with(self, model: impl Into<String>, input: u64, output: u64) -> Self {
        self.with_cached(model, input, output, None)
    }

    /// Price one model (or a `prefix*`), with its cached-input price.
    #[must_use]
    pub fn with_cached(
        self,
        pattern: impl Into<String>,
        input: u64,
        output: u64,
        cached: Option<u64>,
    ) -> Self {
        self.with_price(Price {
            pattern: pattern.into(),
            input,
            output,
            cached,
            long: None,
        })
    }

    /// Add one price as it is, a long-prompt rate included.
    #[must_use]
    pub fn with_price(mut self, price: Price) -> Self {
        self.entries.push(price);
        self
    }

    /// `over`'s prices, then this table's for whatever `over` does not price:
    /// configuration laid over a provider's sheet.
    #[must_use]
    pub fn overlaid(self, over: &PriceTable) -> Self {
        let mut entries = over.entries.clone();
        entries.extend(self.entries);
        Self { entries }
    }

    /// The price this table has for a model: an exact id before a prefix, a
    /// longer prefix before a shorter one, an earlier table (the overlay)
    /// before a later one. `models/` (Gemini's spelling) is ignored.
    #[must_use]
    pub fn price(&self, model: &str) -> Option<&Price> {
        let model = model.strip_prefix("models/").unwrap_or(model);
        let mut best: Option<(usize, &Price)> = None;
        for p in &self.entries {
            if let Some(rank) = p.matches(model)
                && best.is_none_or(|(b, _)| rank > b)
            {
                best = Some((rank, p));
            }
        }
        best.map(|(_, p)| p)
    }

    /// What this usage cost, when the table knows the model.
    #[must_use]
    pub fn micro_usd(&self, model: &str, usage: &Usage) -> Option<u64> {
        self.price(model).map(|p| p.micro_usd(usage))
    }

    /// Whether anything is priced at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// What one turn has spent, and what it is allowed to.
#[derive(Debug)]
pub struct TurnBudget {
    spent: Usage,
    turns: u32,
    started: Instant,
    limit: Budget,
    prices: PriceTable,
    model: String,
    ledgers: Vec<Arc<Ledger>>,
}

impl TurnBudget {
    /// A budget that has spent nothing. Inside [`with_ledgers`], it also
    /// charges and checks those ledgers.
    #[must_use]
    pub fn new(limit: Budget) -> Self {
        Self {
            spent: Usage::default(),
            turns: 0,
            started: Instant::now(),
            limit,
            prices: PriceTable::empty(),
            model: String::new(),
            ledgers: LEDGERS.try_with(Clone::clone).unwrap_or_default(),
        }
    }

    /// Price this turn's usage with a table.
    #[must_use]
    pub fn priced(mut self, model: impl Into<String>, prices: PriceTable) -> Self {
        self.model = model.into();
        self.prices = prices;
        self
    }

    /// Which ceiling has been reached, if any.
    ///
    /// Called before each pass and before each tool dispatch.
    #[must_use]
    pub fn check(&self) -> Option<BudgetKind> {
        if self.limit.max_turns > 0 && self.turns >= self.limit.max_turns {
            return Some(BudgetKind::Turns);
        }
        if self.limit.max_tokens > 0 && self.spent.total_tokens() >= self.limit.max_tokens {
            return Some(BudgetKind::Tokens);
        }
        if self.limit.wall_clock_ms > 0 && self.elapsed_ms() >= self.limit.wall_clock_ms {
            return Some(BudgetKind::WallClock);
        }
        match (self.limit.max_micro_usd, self.spent.micro_usd) {
            (Some(cap), Some(spent)) if cap > 0 && spent >= cap => Some(BudgetKind::Usd),
            // No price table, no money ceiling. Inert, not zero.
            _ => self.ledgers.iter().find_map(|l| l.spent()),
        }
    }

    /// Which budget shared with the agents above (a [`Ledger`]) a pass still
    /// streaming, `pass` so far, would spend: a pass is charged to them only
    /// once it ends, and one pass can be a whole turn (an ACP agent).
    #[must_use]
    pub fn shared_reached(&self, pass: &Usage) -> Option<BudgetKind> {
        self.ledgers.iter().find_map(|l| {
            if l.tokens_left()
                .is_some_and(|left| pass.total_tokens() >= left)
            {
                return Some(BudgetKind::Tokens);
            }
            match (l.micro_usd_left(), pass.micro_usd) {
                (Some(left), Some(spend)) if spend >= left => Some(BudgetKind::Usd),
                _ => None,
            }
        })
    }

    /// Add what a pass cost, pricing it if the table can.
    pub fn charge(&mut self, usage: &Usage) {
        let mut usage = *usage;
        if usage.micro_usd.is_none() {
            usage.micro_usd = self.prices.micro_usd(&self.model, &usage);
        }
        for l in &self.ledgers {
            l.charge(&usage);
        }
        self.spent += usage;
    }

    /// Record that another pass has been taken.
    pub fn begin_pass(&mut self) {
        self.turns = self.turns.saturating_add(1);
    }

    /// How many passes have begun.
    #[must_use]
    pub fn turns(&self) -> u32 {
        self.turns
    }

    /// What has been spent.
    #[must_use]
    pub fn spent(&self) -> &Usage {
        &self.spent
    }

    /// How long the turn has been running.
    #[must_use]
    pub fn elapsed_ms(&self) -> u64 {
        self.started
            .elapsed()
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX)
    }

    /// What is left on the wall clock, for a timeout on a pass.
    #[must_use]
    pub fn remaining_ms(&self) -> Option<u64> {
        if self.limit.wall_clock_ms == 0 {
            return None;
        }
        Some(self.limit.wall_clock_ms.saturating_sub(self.elapsed_ms()))
    }

    /// The ceilings themselves.
    #[must_use]
    pub fn limit(&self) -> &Budget {
        &self.limit
    }
}

#[cfg(test)]
mod tests {
    use super::{Ledger, PriceTable, TurnBudget, with_ledgers};
    use orrery_proto::{Budget, BudgetKind, Usage};

    #[tokio::test]
    async fn a_shared_ledger_stops_every_run_charging_it() {
        let parent = Ledger::of(&Budget {
            max_micro_usd: Some(10),
            ..Budget::default()
        })
        .expect("capped");
        assert!(
            Ledger::of(&Budget::default()).is_none(),
            "uncapped shares nothing"
        );
        let spend = |m| Usage {
            micro_usd: Some(m),
            ..Usage::default()
        };
        // Two children under one parent: each alone is under its own cap,
        // together they spend the parent's.
        let a = with_ledgers(vec![parent.clone()], async {
            let mut b = TurnBudget::new(Budget::default());
            b.charge(&spend(6));
            b.check()
        })
        .await;
        assert_eq!(a, None);
        let b = with_ledgers(vec![parent.clone()], async {
            let mut b = TurnBudget::new(Budget::default());
            b.charge(&spend(4));
            b.check()
        })
        .await;
        assert_eq!(b, Some(BudgetKind::Usd));
        assert_eq!(parent.micro_usd_left(), Some(0));
        assert_eq!(
            TurnBudget::new(Budget::default()).check(),
            None,
            "outside the scope"
        );
    }

    #[tokio::test]
    async fn a_pass_still_streaming_reaches_a_shared_ledger() {
        let parent = Ledger::of(&Budget {
            max_tokens: 100,
            ..Budget::default()
        })
        .expect("capped");
        let tokens = |n| Usage {
            input_tokens: n,
            ..Usage::default()
        };
        let (under, over) = with_ledgers(vec![parent.clone()], async {
            let mut b = TurnBudget::new(Budget::default());
            b.charge(&tokens(60));
            (b.shared_reached(&tokens(30)), b.shared_reached(&tokens(40)))
        })
        .await;
        assert_eq!(under, None, "60 spent + 30 in flight is under 100");
        assert_eq!(over, Some(BudgetKind::Tokens), "60 + 40 reaches it");
        assert_eq!(
            TurnBudget::new(Budget::default()).shared_reached(&tokens(1_000)),
            None,
            "no shared budget outside the scope"
        );
    }

    #[test]
    fn zero_is_unmetered() {
        let budget = TurnBudget::new(Budget::default());
        assert_eq!(budget.check(), None, "a default budget stops nothing");
    }

    #[test]
    fn turns_stop_at_the_ceiling() {
        let mut budget = TurnBudget::new(Budget {
            max_turns: 2,
            ..Budget::default()
        });
        budget.begin_pass();
        assert_eq!(budget.check(), None);
        budget.begin_pass();
        assert_eq!(budget.check(), Some(BudgetKind::Turns));
    }

    #[test]
    fn money_is_inert_without_a_price_table() {
        let mut budget = TurnBudget::new(Budget {
            max_micro_usd: Some(1),
            ..Budget::default()
        });
        budget.charge(&Usage {
            input_tokens: 1_000_000,
            output_tokens: 1_000_000,
            ..Usage::default()
        });
        assert_eq!(
            budget.check(),
            None,
            "an unpriced model must not trip a money ceiling"
        );

        let mut priced = TurnBudget::new(Budget {
            max_micro_usd: Some(1),
            ..Budget::default()
        })
        .priced("m", PriceTable::empty().with("m", 3_000_000, 15_000_000));
        priced.charge(&Usage {
            input_tokens: 1_000_000,
            ..Usage::default()
        });
        assert_eq!(priced.check(), Some(BudgetKind::Usd));
    }

    #[test]
    fn a_price_bills_cache_hits_at_the_cached_rate_and_the_rest_as_input() {
        // $0.50 in, $3.00 out, $0.05 cached, per million.
        let t = PriceTable::empty().with_cached(
            "gemini-3-flash-preview",
            500_000,
            3_000_000,
            Some(50_000),
        );
        let usage = Usage {
            input_tokens: 1_000_000,
            output_tokens: 100_000,
            cache_hits: 400_000,
            micro_usd: None,
        };
        // 600k × 0.50 + 400k × 0.05 + 100k × 3.00 = 0.30 + 0.02 + 0.30
        assert_eq!(t.micro_usd("gemini-3-flash-preview", &usage), Some(620_000));
        assert_eq!(
            t.micro_usd("models/gemini-3-flash-preview", &usage),
            Some(620_000)
        );
        assert_eq!(
            t.micro_usd("gemini-2.5-pro", &usage),
            None,
            "unknown stays unknown"
        );
    }

    /// Claude Haiku 5.5: $0.10 / $0.50 up to a 100K-token prompt, $0.50 / $2.50
    /// above it, each request on its own prompt length.
    #[test]
    fn a_long_prompt_is_billed_at_the_long_rate() {
        let t = PriceTable::empty().with_price(super::Price {
            pattern: "claude-haiku-5-5".into(),
            input: 100_000,
            output: 500_000,
            cached: Some(10_000),
            long: Some((100_000, 500_000, 2_500_000, Some(50_000))),
        });
        let short = Usage {
            input_tokens: 100_000,
            output_tokens: 10_000,
            cache_hits: 0,
            micro_usd: None,
        };
        // 100k × 0.10 + 10k × 0.50 = 0.010 + 0.005
        assert_eq!(t.micro_usd("claude-haiku-5-5", &short), Some(15_000));
        let long = Usage {
            input_tokens: 200_000,
            output_tokens: 10_000,
            cache_hits: 100_000,
            micro_usd: None,
        };
        // 100k × 0.50 + 100k × 0.05 + 10k × 2.50 = 0.05 + 0.005 + 0.025
        assert_eq!(t.micro_usd("claude-haiku-5-5", &long), Some(80_000));
    }

    #[test]
    fn exact_beats_prefix_longer_prefix_beats_shorter_and_the_overlay_wins() {
        let sheet = PriceTable::empty()
            .with("claude-opus-5*", 5, 25)
            .with("claude-opus-5-5*", 4, 20)
            .with("*", 0, 0);
        assert_eq!(
            sheet.price("claude-opus-5-20260101").map(|p| p.input),
            Some(5)
        );
        assert_eq!(sheet.price("claude-opus-5-5").map(|p| p.input), Some(4));
        assert_eq!(sheet.price("anything").map(|p| p.input), Some(0));
        let config = PriceTable::empty().with("claude-opus-5-5", 1, 2);
        let both = sheet.overlaid(&config);
        assert_eq!(
            both.price("claude-opus-5-5").map(|p| p.input),
            Some(1),
            "configuration wins"
        );
        assert_eq!(
            both.price("claude-opus-5-9").map(|p| p.input),
            Some(5),
            "the sheet still prices the rest"
        );
    }
}
