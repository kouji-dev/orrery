//! Resolved configuration, into the kernel.
//!
//! # The root cause this module removes
//!
//! Five `TODO(plan-10)` markers — a hardcoded [`PriceTable`], a hardcoded
//! [`RetryPolicy`], a hand-picked [`ProviderChoice`], a kernel-shaped
//! [`ResolvedConfig`] built by hand, and a `ResolvedManifest` with nothing to
//! fill it — all said the same thing in different words: `orrery-harness` did
//! not depend on `orrery-config`, so there was no path from a file on disk to
//! the running kernel. The consequence was measurable rather than theoretical:
//! `maxUsd` was **inert in every build**, because nothing ever gave the kernel a
//! price table and an unpriced model has no money ceiling.
//!
//! This module is that path, and it is the only one: the kernel still takes
//! plain values and still knows nothing about layers, profiles or trust.
//!
//! # The profile is an overlay
//!
//! Every key here is read twice — once under `profile.<name>.`, once bare — and
//! the profile wins. That is the same rule `config explain` prints, so what the
//! command says is in force and what the kernel runs on cannot disagree.
//!
//! # Prices are per model, and absent means absent
//!
//! ```toml
//! [budget]
//! maxUsd = 2.50          # or maxMicroUsd = 2_500_000
//!
//! [prices."vendorco-large"]
//! inputPerMillion = 3_000_000    # micro-USD per million input tokens
//! outputPerMillion = 15_000_000
//! ```
//!
//! A model nobody priced stays unpriced. A price table that guessed would make
//! a budget report "under budget" for a session that spent a hundred dollars,
//! which is worse than a ceiling that does not fire.

use orrery_config::provenance::Provenanced;
use orrery_kernel::{KernelConfig, PriceTable, RetryPolicy};
use orrery_proto::Budget;

/// One key, read through the profile overlay first and the bare key second.
struct Keys<'a> {
    values: &'a Provenanced,
    prefix: Option<String>,
}

impl<'a> Keys<'a> {
    fn new(values: &'a Provenanced, profile: &str) -> Self {
        let prefix = if profile.is_empty() {
            None
        } else {
            Some(format!("profile.{profile}."))
        };
        Self { values, prefix }
    }

    /// Every spelling of one key, closest first.
    fn candidates(&self, key: &str) -> Vec<String> {
        match &self.prefix {
            Some(prefix) => vec![format!("{prefix}{key}"), key.to_owned()],
            None => vec![key.to_owned()],
        }
    }

    fn str(&self, key: &str) -> Option<&'a str> {
        self.candidates(key)
            .into_iter()
            .find_map(|k| self.values.str(&k))
    }

    fn int(&self, key: &str) -> Option<i64> {
        self.candidates(key)
            .into_iter()
            .find_map(|k| self.values.int(&k))
    }

    fn bool(&self, key: &str) -> Option<bool> {
        self.candidates(key)
            .into_iter()
            .find_map(|k| self.values.bool(&k))
    }

    /// A money amount, written either as micro-USD or as plain dollars.
    ///
    /// `maxUsd = 2.5` is what a person writes; `maxMicroUsd` is what the kernel
    /// counts in. Both are read, the explicit micro amount wins, and a negative
    /// number is treated as absent rather than as a ceiling of zero — "stop
    /// immediately" is not what anybody means by a negative budget.
    fn micro_usd(&self, key: &str) -> Option<u64> {
        if let Some(micro) = self.int(&format!("{key}MicroUsd")) {
            return u64::try_from(micro).ok();
        }
        let dollars = self
            .candidates(&format!("{key}Usd"))
            .into_iter()
            .find_map(|k| self.values.winner(&k))?;
        let amount = dollars
            .value
            .as_float()
            .or_else(|| dollars.value.as_integer().map(|n| n as f64))?;
        if amount < 0.0 {
            return None;
        }
        Some((amount * 1_000_000.0) as u64)
    }

    fn u32(&self, key: &str) -> Option<u32> {
        self.int(key).and_then(|n| u32::try_from(n).ok())
    }

    fn u64(&self, key: &str) -> Option<u64> {
        self.int(key).and_then(|n| u64::try_from(n).ok())
    }
}

/// Fold a resolved configuration into the shape the kernel runs on.
///
/// `base` is what a build already decided — the model id the provider actually
/// answers to, most of all — and every field a file does not mention is left
/// exactly as it was. A config that says nothing changes nothing, which is what
/// makes turning this on safe for a workspace with no `.orrery` at all.
#[must_use]
pub fn kernel_config(values: &Provenanced, profile: &str, base: KernelConfig) -> KernelConfig {
    let keys = Keys::new(values, profile);
    let mut out = base;

    if let Some(model) = keys.str("model") {
        out.model = model.to_owned();
    }
    if let Some(prompt) = keys.str("systemPrompt") {
        out.system_prompt = prompt.to_owned();
    }

    out.budget = Budget {
        max_turns: keys.u32("budget.maxTurns").unwrap_or(out.budget.max_turns),
        max_tokens: keys
            .u64("budget.maxTokens")
            .unwrap_or(out.budget.max_tokens),
        wall_clock_ms: keys
            .u64("budget.wallClockMs")
            .unwrap_or(out.budget.wall_clock_ms),
        max_micro_usd: keys.micro_usd("budget.max").or(out.budget.max_micro_usd),
    };

    out.retry = RetryPolicy {
        max_attempts: keys
            .u32("retry.maxAttempts")
            .unwrap_or(out.retry.max_attempts),
        base_ms: keys.u64("retry.baseMs").unwrap_or(out.retry.base_ms),
        max_ms: keys.u64("retry.maxMs").unwrap_or(out.retry.max_ms),
        jitter: keys.bool("retry.jitter").unwrap_or(out.retry.jitter),
    };

    if let Some(n) = keys.u64("maxOutputTokens") {
        out.max_output_tokens = n;
    }
    if let Some(n) = keys.u64("contextReserveTokens") {
        out.context_reserve_tokens = n;
    }

    let prices = price_table(values, profile);
    if !prices.is_empty() {
        out.prices = prices;
    }
    out
}

/// The provider a config names, if it names one.
///
/// ```toml
/// [provider]
/// kind = "vendorco"                 # any registered provider id
/// model = "vendorco-large"
/// baseUrl = "http://127.0.0.1:9"    # a gateway, or a test loopback server
/// ```
///
/// Every key but `kind` is carried over **unread**, camelCase folded to
/// snake_case, and handed to whichever extension registered that id. Core used
/// to hold a `match` here over four vendor names, two well-known localhost
/// ports and a default model — and a second copy of the same table lived in
/// `orrery-cli`. The copies had already drifted.
///
/// `kind = "fixture"` is the one shape read here, because it takes a *list*:
/// one `.jsonl` per pass, which a flat table of strings cannot carry.
///
/// An id nothing registered still comes back as a choice. `Harness::build` is
/// where it is reported, with a message listing what this build does have —
/// one answer for the flag and the file, instead of a parser that refuses a
/// word the config route would have accepted.
#[must_use]
pub fn provider_choice(values: &Provenanced, profile: &str) -> Option<crate::ProviderChoice> {
    let keys = Keys::new(values, profile);
    let kind = keys.str("provider.kind")?;
    if kind == FIXTURE {
        let passes: Vec<std::path::PathBuf> = keys
            .candidates("provider.passes")
            .into_iter()
            .map(|k| values.strings(&k))
            .find(|v| !v.is_empty())?
            .into_iter()
            .map(std::path::PathBuf::from)
            .collect();
        return Some(crate::ProviderChoice::Fixture { passes });
    }
    Some(crate::ProviderChoice::Named {
        id: kind.to_owned(),
        settings: provider_settings(values, profile),
    })
}

/// The one provider id this module reads rather than forwards.
///
/// Not a vendor: a fixture is a testing facility that replays a committed
/// stream, and it is named here because its `passes` is a list and every other
/// key in a `[provider]` table is a string.
const FIXTURE: &str = "fixture";

/// Every `[provider]` key but `kind`, as opaque data.
///
/// Read off the key list rather than deserialised, for the same reason
/// [`price_table`] is: a struct with `model` and `base_url` fields would be
/// core having an opinion about what a provider needs, and the next provider
/// needs a different one.
///
/// `baseUrl` becomes `base_url`: a person writes camelCase in TOML, as every
/// other key in this file does, and a provider reads the snake_case name the
/// published `ProviderSettings` accessors use.
fn provider_settings(values: &Provenanced, profile: &str) -> orrery_ext_api::def::ProviderSettings {
    let mut settings = orrery_ext_api::def::ProviderSettings::new();
    let mut roots = vec!["provider".to_owned()];
    if !profile.is_empty() {
        // The overlay is applied second so it wins, which is the same
        // precedence `config explain` prints.
        roots.push(format!("profile.{profile}.provider"));
    }
    for root in roots {
        let dotted = format!("{root}.");
        for key in values.keys_under(&root) {
            let Some(rest) = key.strip_prefix(&dotted) else {
                continue;
            };
            if rest == "kind" {
                continue;
            }
            if let Some(value) = values.str(key) {
                settings = settings.with(snake_case(rest), value);
            }
        }
    }
    settings
}

/// `baseUrl` → `base_url`. A dot in the key is left alone, so a nested table a
/// provider declares for itself keeps its shape.
fn snake_case(key: &str) -> String {
    let mut out = String::with_capacity(key.len() + 2);
    for c in key.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// Every `[prices.<model>]` table in force, profile overlay included.
///
/// Read off the key list rather than deserialised, so that a model id with a
/// dot in it — every Anthropic id has one — still resolves: the model name is
/// whatever sits between `prices.` and the final field.
#[must_use]
pub fn price_table(values: &Provenanced, profile: &str) -> PriceTable {
    let mut table = PriceTable::empty();
    let mut roots = Vec::new();
    if !profile.is_empty() {
        roots.push(format!("profile.{profile}.prices"));
    }
    roots.push("prices".to_owned());

    let mut seen: Vec<String> = Vec::new();
    for root in roots {
        let dotted = format!("{root}.");
        for key in values.keys_under(&root) {
            let Some(rest) = key.strip_prefix(&dotted) else {
                continue;
            };
            let Some((model, field)) = rest.rsplit_once('.') else {
                continue;
            };
            if field != "inputPerMillion" || seen.iter().any(|m| m == model) {
                continue;
            }
            let input = values.int(key).and_then(|n| u64::try_from(n).ok());
            let output = values
                .int(&format!("{dotted}{model}.outputPerMillion"))
                .and_then(|n| u64::try_from(n).ok());
            let (Some(input), Some(output)) = (input, output) else {
                continue;
            };
            // A quoted key keeps its quotes in the dotted path; the model id is
            // what is inside them.
            let model = model.trim_matches('"').to_owned();
            table = table.with(model.clone(), input, output);
            seen.push(model);
        }
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_config::layer::LayerFile;
    use orrery_proto::{Layer, Usage};

    fn values(text: &str) -> Provenanced {
        orrery_config::merge::merge(&[LayerFile::new(Layer::User, "user.toml", text)])
            .expect("the fixture parses")
            .values
    }

    #[test]
    fn a_file_that_says_nothing_changes_nothing() {
        let base = KernelConfig::default();
        let out = kernel_config(&values(""), "", KernelConfig::default());
        assert_eq!(out.model, base.model);
        assert_eq!(out.budget, base.budget);
        assert_eq!(out.retry, base.retry);
        assert_eq!(out.max_output_tokens, base.max_output_tokens);
        assert!(out.prices.is_empty(), "and nothing is priced");
    }

    #[test]
    fn budget_retry_and_prices_come_from_the_file() {
        let out = kernel_config(
            &values(
                "model = \"m\"\n\
                 [budget]\nmaxTurns = 4\nmaxUsd = 2.5\n\
                 [retry]\nmaxAttempts = 1\njitter = false\n\
                 [prices.m]\ninputPerMillion = 3000000\noutputPerMillion = 15000000\n",
            ),
            "",
            KernelConfig::default(),
        );
        assert_eq!(out.model, "m");
        assert_eq!(out.budget.max_turns, 4);
        assert_eq!(out.budget.max_micro_usd, Some(2_500_000));
        assert_eq!(out.retry.max_attempts, 1);
        assert!(!out.retry.jitter);

        // And the ceiling is no longer inert: the table prices the model.
        let usage = Usage {
            input_tokens: 1_000_000,
            output_tokens: 0,
            ..Usage::default()
        };
        assert_eq!(out.prices.micro_usd("m", &usage), Some(3_000_000));
        assert_eq!(out.prices.micro_usd("another", &usage), None);
    }

    #[test]
    fn the_profile_overlay_wins() {
        let vals = values(
            "model = \"base\"\n\
             [budget]\nmaxTurns = 4\n\
             [profile.review]\nmodel = \"reviewer\"\n\
             [profile.review.budget]\nmaxTurns = 1\n",
        );
        let out = kernel_config(&vals, "review", KernelConfig::default());
        assert_eq!(out.model, "reviewer");
        assert_eq!(out.budget.max_turns, 1);

        // A profile that sets nothing falls through to the bare keys.
        let plain = kernel_config(&vals, "other", KernelConfig::default());
        assert_eq!(plain.model, "base");
        assert_eq!(plain.budget.max_turns, 4);
    }

    /// Round 5, item 2, as task B4 leaves it: configuration can select a real
    /// provider, and core learns nothing about which one.
    ///
    /// The id here is deliberately one no build registers. That is the point:
    /// this function no longer has a list to be absent from, so a stranger's
    /// provider parses exactly as a first-party one does and the build is where
    /// "nothing registered that" is reported.
    #[test]
    fn config_can_select_a_real_provider() {
        let vals = values(
            "[provider]\nkind = \"vendorco\"\nmodel = \"vendorco-large\"\n\
             credential = \"work-key\"\nbaseUrl = \"http://127.0.0.1:9\"\n",
        );
        match provider_choice(&vals, "").expect("a provider is named") {
            crate::ProviderChoice::Named { id, settings } => {
                assert_eq!(id, "vendorco");
                assert_eq!(settings.model(), Some("vendorco-large"));
                // camelCase in the file, snake_case at the seam.
                assert_eq!(settings.base_url(), Some("http://127.0.0.1:9"));
                // A key core has never heard of is carried anyway, unread.
                assert_eq!(settings.get("credential"), Some("work-key"));
                assert_eq!(settings.get("kind"), None, "the id is not a setting");
            }
            other => panic!("wrong variant: {other:?}"),
        }

        // A file that names no provider leaves the choice to the caller.
        assert!(provider_choice(&values(""), "").is_none());
        // And a profile can point one profile at a real model and leave the
        // rest on fixtures.
        let split = values(
            "[provider]\nkind = \"fixture\"\npasses = [\"a.jsonl\"]\n\
             [profile.live.provider]\nkind = \"vendorco\"\n",
        );
        assert!(matches!(
            provider_choice(&split, "live"),
            Some(crate::ProviderChoice::Named { .. })
        ));
        assert!(matches!(
            provider_choice(&split, "other"),
            Some(crate::ProviderChoice::Fixture { .. })
        ));
    }

    /// The `[provider]` table is handed over whole, and the profile overlay
    /// wins key by key.
    #[test]
    fn the_provider_table_is_carried_over_unread() {
        let vals = values(
            "[provider]\nkind = \"vendorco\"\nbaseUrl = \"http://a\"\nseats = \"4\"\n\
             [profile.live.provider]\nkind = \"vendorco\"\nbaseUrl = \"http://b\"\n",
        );
        let Some(crate::ProviderChoice::Named { settings, .. }) = provider_choice(&vals, "live")
        else {
            panic!("a provider is named")
        };
        assert_eq!(settings.base_url(), Some("http://b"), "the overlay wins");
        assert_eq!(settings.get("seats"), Some("4"), "and the rest is kept");
    }

    #[test]
    fn a_model_id_with_dots_in_it_still_prices() {
        let table = price_table(
            &values(
                "[prices.\"vendorco-large-4-5\"]\n\
                 inputPerMillion = 3000000\noutputPerMillion = 15000000\n",
            ),
            "",
        );
        let usage = Usage {
            input_tokens: 1_000_000,
            output_tokens: 1_000_000,
            ..Usage::default()
        };
        assert_eq!(
            table.micro_usd("vendorco-large-4-5", &usage),
            Some(18_000_000)
        );
    }
}
