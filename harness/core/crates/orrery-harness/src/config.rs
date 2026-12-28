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
    /// counts in. Both are read, the explicit micro amount wins beside the
    /// other, and what a profile says in either wins over both outside it. A
    /// negative number is refused when the layers are read.
    fn micro_usd(&self, key: &str) -> Option<u64> {
        let exact = self.candidates(&format!("{key}MicroUsd"));
        let dollars = self.candidates(&format!("{key}Usd"));
        exact.iter().zip(&dollars).find_map(|(exact, dollars)| {
            if let Some(micro) = self.values.int(exact) {
                return u64::try_from(micro).ok();
            }
            let value = &self.values.winner(dollars)?.value;
            let amount = value
                .as_float()
                .or_else(|| value.as_integer().map(|n| n as f64))
                .filter(|n| *n >= 0.0)?;
            let micro = (amount * 1_000_000.0).round() as u64;
            // 0 is no limit, which a very small one is not.
            Some(if amount > 0.0 { micro.max(1) } else { 0 })
        })
    }

    /// A share of the window. A value outside 0 to 1 is refused when the
    /// layers are read (`orrery_config::validate`), so it never reaches here.
    fn share(&self, key: &str) -> Option<f64> {
        let slot = self
            .candidates(key)
            .into_iter()
            .find_map(|k| self.values.winner(&k))?;
        slot.value
            .as_float()
            .or_else(|| slot.value.as_integer().map(|n| n as f64))
    }

    fn u32(&self, key: &str) -> Option<u32> {
        self.int(key).and_then(|n| u32::try_from(n).ok())
    }

    fn u64(&self, key: &str) -> Option<u64> {
        self.int(key).and_then(|n| u64::try_from(n).ok())
    }
}

/// The output a pass may ask for when neither `maxOutputTokens` nor the
/// model's listing says (performance audit item 74: 4,096 cut real answers).
pub const DEFAULT_MAX_OUTPUT_TOKENS: u64 = 16_384;

/// How many passes `orrery run -p` makes when no layer sets `[budget]
/// maxTurns`: nobody is watching to press Esc on a loop.
pub const UNATTENDED_MAX_TURNS: u32 = 200;

/// How many times in a row the same calls may give the same results before the
/// run ends, when no layer sets `[tools] repeatLimit` (decision 0201 §4).
pub const REPEAT_LIMIT: u32 = 5;

/// The output one pass asks for: `maxOutputTokens` capped by the model's
/// limit, else the model's limit, else [`DEFAULT_MAX_OUTPUT_TOKENS`]. A zero
/// on either side counts as unset.
#[must_use]
pub fn output_limit(configured: Option<u64>, model: Option<u64>) -> u64 {
    let (configured, model) = (configured.filter(|n| *n > 0), model.filter(|n| *n > 0));
    match (configured, model) {
        (Some(c), Some(m)) => c.min(m),
        (Some(n), None) | (None, Some(n)) => n,
        (None, None) => DEFAULT_MAX_OUTPUT_TOKENS,
    }
}

/// `[budget] maxTurns` for `orrery run -p`: [`UNATTENDED_MAX_TURNS`] when no
/// layer sets it, `None` (the layers' own) when one does, `0` included.
#[must_use]
pub fn unattended_max_turns(values: &Provenanced, profile: &str) -> Option<u32> {
    Keys::new(values, profile)
        .int("budget.maxTurns")
        .is_none()
        .then_some(UNATTENDED_MAX_TURNS)
}

/// Fold a resolved configuration into the shape the kernel runs on.
///
/// `base` is what a build already decided — the model id the provider actually
/// answers to, most of all — and every field a file does not mention is left
/// exactly as it was. A config that says nothing changes nothing, which is what
/// makes turning this on safe for a workspace with no `.orrery` at all. The
/// one exception: `max_output_tokens` is always [`output_limit`]'s.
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
    // How long one tool call may run (decision 0032 §3); the model's
    // `timeout_ms` still shortens or lengthens one call.
    if let Some(ms) = keys.u64("budget.toolTimeoutMs").filter(|ms| *ms > 0) {
        out.tool_budget.wall_clock_ms = ms;
    }

    out.retry = RetryPolicy {
        max_attempts: keys
            .u32("retry.maxAttempts")
            .unwrap_or(out.retry.max_attempts),
        base_ms: keys.u64("retry.baseMs").unwrap_or(out.retry.base_ms),
        max_ms: keys.u64("retry.maxMs").unwrap_or(out.retry.max_ms),
        jitter: keys.bool("retry.jitter").unwrap_or(out.retry.jitter),
    };

    out.max_output_tokens = output_limit(keys.u64("maxOutputTokens"), None);
    if let Some(n) = keys.u64("contextReserveTokens") {
        out.context_reserve_tokens = Some(n);
    }
    if let Some(n) = keys.share("compaction.at") {
        out.compaction_at = n;
    }
    if let Some(n) = keys.share("tools.clearAt") {
        out.clear_at = n;
    }
    if let Some(n) = keys.share("tools.outputShare") {
        out.output_share = n;
    }
    if let Some(n) = keys.u64("tools.outputMaxTokens").filter(|n| *n > 0) {
        out.output_max_tokens = n;
    }
    out.repeat_limit = keys.u32("tools.repeatLimit").unwrap_or(REPEAT_LIMIT);

    let prices = price_table(values, profile);
    if !prices.is_empty() {
        out.prices = prices;
    }
    let windows = window_table(values, profile);
    if !windows.is_empty() {
        out.windows = windows;
    }
    out
}

/// What the layers say about the top (decisions 0116, 0117, 0118).
#[must_use]
pub fn top_settings(
    resolved: &orrery_config::ResolvedConfig,
    cwd: &std::path::Path,
) -> crate::top::TopSettings {
    let keys = Keys::new(&resolved.values, &resolved.profile.name);
    let files = keys
        .candidates("instructions.files")
        .into_iter()
        .find(|k| resolved.values.winner(k).is_some())
        .map_or_else(crate::top::default_instruction_files, |k| {
            resolved.values.strings(&k)
        });
    crate::top::TopSettings {
        cwd: Some(cwd.to_path_buf()),
        user_dir: orrery_config::layer::user_dir(),
        trusted: resolved.trust.is_trusted(),
        files,
        share: keys
            .share("instructions.share")
            .unwrap_or(crate::top::DEFAULT_INSTRUCTIONS_SHARE),
        append: keys.str("systemPromptAppend").map(str::to_owned),
        environment: true,
    }
}

/// `skills.indexShare`: the index's part of the window.
#[must_use]
pub fn skills_index_share(values: &Provenanced, profile: &str) -> f64 {
    Keys::new(values, profile)
        .share("skills.indexShare")
        .unwrap_or(0.01)
}

/// `tools.deferAt`: past this share of the window a group is found by search.
#[must_use]
pub fn tools_defer_at(values: &Provenanced, profile: &str) -> f64 {
    Keys::new(values, profile)
        .share("tools.deferAt")
        .unwrap_or(0.10)
}

/// `[extensions.<id>] deferred`: which groups are set by hand, as
/// `(searchable, declared)`.
#[must_use]
pub fn deferred_extensions(values: &Provenanced) -> (Vec<String>, Vec<String>) {
    let (mut on, mut off) = (Vec::new(), Vec::new());
    for key in values.keys_under("extensions") {
        let Some(id) = key
            .strip_prefix("extensions.")
            .and_then(|r| r.strip_suffix(".deferred"))
        else {
            continue;
        };
        match values.bool(key) {
            Some(true) => on.push(id.to_owned()),
            Some(false) => off.push(id.to_owned()),
            None => {}
        }
    }
    (on, off)
}

/// The agent files discovery found (decisions 0013, 0021), handed to the
/// `agents` extension when it is declared: `$found` is a list of
/// `{ path, layer }`, closest layer's per name; `$workspace` is where a
/// relative `dirs` entry starts; `$user` is `~/.orrery`, where `/agents create`
/// writes. Nothing is added for an undeclared one.
#[must_use]
pub fn with_agent_files(
    mut params: std::collections::BTreeMap<String, serde_json::Value>,
    manifest: &orrery_config::discover::DiscoveryManifest,
    workspace: &std::path::Path,
) -> std::collections::BTreeMap<String, serde_json::Value> {
    if let Some(entry) = params.get_mut("agents")
        && let Some(table) = entry.as_object_mut()
    {
        let found: Vec<serde_json::Value> = manifest
            .agents
            .iter()
            .map(|d| serde_json::json!({ "path": d.source.display().to_string(), "layer": format!("{:?}", d.layer).to_lowercase() }))
            .collect();
        table.insert("$found".to_owned(), serde_json::Value::Array(found));
        table.insert(
            "$workspace".to_owned(),
            serde_json::Value::String(workspace.display().to_string()),
        );
        // Where `/agents create` writes by default (decision 0021).
        if let Some(user) = orrery_config::layer::user_dir() {
            table.insert(
                "$user".to_owned(),
                serde_json::Value::String(user.display().to_string()),
            );
        }
    }
    params
}

/// Each declared extension's parameters: the keys of its `[extensions.<id>]`
/// table, as one JSON object per id (decision 0010).
#[must_use]
pub fn extension_params(
    values: &Provenanced,
) -> std::collections::BTreeMap<String, serde_json::Value> {
    let mut out: std::collections::BTreeMap<String, serde_json::Value> =
        std::collections::BTreeMap::new();
    for key in values.keys_under("extensions") {
        let Some(rest) = key.strip_prefix("extensions.") else {
            continue;
        };
        let mut parts = rest.splitn(2, '.');
        let Some(id) = parts.next() else { continue };
        let entry = out
            .entry(id.to_owned())
            .or_insert_with(|| serde_json::json!({}));
        let Some(field) = parts.next() else { continue };
        let Some(slot) = values.winner(key) else {
            continue;
        };
        let value = serde_json::to_value(&slot.value).unwrap_or(serde_json::Value::Null);
        // `a.b` inside the table becomes nested objects.
        let mut at = entry;
        let segments: Vec<&str> = field.split('.').collect();
        for (i, seg) in segments.iter().enumerate() {
            if i + 1 == segments.len() {
                at[*seg] = value.clone();
            } else {
                if !at[*seg].is_object() {
                    at[*seg] = serde_json::json!({});
                }
                at = &mut at[*seg];
            }
        }
    }
    out
}

/// Core's ceiling on the agent tree (decision 0011 §1), from `[tree]`.
///
/// ```toml
/// [tree]
/// maxDepth = 2        # levels below the main agent
/// maxChildren = 4     # children per agent
/// maxConcurrent = 4   # agents busy at once
/// maxAgents = 16      # agents in a run
/// ```
///
/// A value can only **lower** the built-in ceiling, never raise it.
#[must_use]
pub fn tree_limits(values: &Provenanced, profile: &str) -> orrery_agents::AgentLimits {
    let keys = Keys::new(values, profile);
    let ceiling = orrery_agents::AgentLimits::default();
    ceiling.narrowed(orrery_agents::AgentLimits {
        max_depth: keys.u32("tree.maxDepth").unwrap_or(ceiling.max_depth),
        max_children: keys.u32("tree.maxChildren").unwrap_or(ceiling.max_children),
        max_concurrent: keys
            .u32("tree.maxConcurrent")
            .unwrap_or(ceiling.max_concurrent),
        max_agents: keys.u32("tree.maxAgents").unwrap_or(ceiling.max_agents),
    })
}

/// How long agents wait and close (decision 0014 §2, §6), from `[agents]`:
///
/// ```toml
/// [agents]
/// closeGrace = 5       # seconds an extension's agents get to wind down
/// waitTimeout = 600    # seconds an ask, a wait_for or a lock waits at most
/// ```
///
/// Each can only **lower** the built-in value, never raise it.
#[must_use]
pub fn agent_timing(values: &Provenanced, profile: &str) -> orrery_agents::Timing {
    let keys = Keys::new(values, profile);
    let base = orrery_agents::Timing::default();
    let secs = |key: &str, ceiling: std::time::Duration| {
        keys.u32(key)
            .map(|s| std::time::Duration::from_secs(u64::from(s)).min(ceiling))
            .unwrap_or(ceiling)
    };
    orrery_agents::Timing {
        close_grace: secs("agents.closeGrace", base.close_grace),
        wait: secs("agents.waitTimeout", base.wait),
        ..base
    }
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
    let Some(kind) = keys.str("provider.kind") else {
        // No single `[provider]` table: the one `[providers]` says is in use.
        let id = keys.str(&format!("{PROVIDERS}.default"))?;
        return Some(crate::ProviderChoice::Named {
            id: id.to_owned(),
            settings: settings_under(values, profile, &format!("{PROVIDERS}.{id}"), &[]),
        });
    };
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

/// The table many providers are set up under, one in use.
///
/// ```toml
/// [providers]
/// default = "vendorco"          # the one in use
///
/// [providers.vendorco]
/// model = "vendorco-large"
///
/// [providers.otherco]
/// baseUrl = "http://127.0.0.1:9"
/// ```
///
/// Read after the single `[provider]` table, which still wins where both are
/// written: it is the older spelling and a file that has it meant it. The
/// interactive client writes this one, to the user layer — see
/// `orrery_config::edit`.
pub const PROVIDERS: &str = "providers";

/// Every provider a config has set up, with its settings, in the order written.
///
/// What the model picker offers and `orrery models` lists: one row per
/// provider somebody configured, not per provider the build links. A single
/// `[provider]` table counts as one.
#[must_use]
pub fn configured_providers(
    values: &Provenanced,
    profile: &str,
) -> Vec<(String, orrery_ext_api::def::ProviderSettings)> {
    let mut ids: Vec<String> = Vec::new();
    let mut roots = vec![PROVIDERS.to_owned()];
    if !profile.is_empty() {
        roots.push(format!("profile.{profile}.{PROVIDERS}"));
    }
    for root in &roots {
        let dotted = format!("{root}.");
        for key in values.keys_under(root) {
            let Some((id, _field)) = key
                .strip_prefix(&dotted)
                .and_then(|rest| rest.split_once('.'))
            else {
                continue;
            };
            let id = id.trim_matches('"').to_owned();
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    let mut out: Vec<(String, orrery_ext_api::def::ProviderSettings)> = ids
        .into_iter()
        .map(|id| {
            let settings = settings_under(values, profile, &format!("{PROVIDERS}.{id}"), &[]);
            (id, settings)
        })
        .collect();
    if let Some(kind) = Keys::new(values, profile).str("provider.kind")
        && kind != FIXTURE
        && !out.iter().any(|(id, _)| id == kind)
    {
        out.push((kind.to_owned(), provider_settings(values, profile)));
    }
    out
}

/// The models added to each configured provider by hand (`models = [...]`
/// in its table), the profile's overlay included.
#[must_use]
pub fn saved_models(
    values: &Provenanced,
    profile: &str,
) -> std::collections::BTreeMap<String, Vec<String>> {
    configured_providers(values, profile)
        .into_iter()
        .map(|(id, _)| {
            let mut models = values.strings(&format!("{PROVIDERS}.{id}.models"));
            if !profile.is_empty() {
                for model in values.strings(&format!("profile.{profile}.{PROVIDERS}.{id}.models")) {
                    if !models.contains(&model) {
                        models.push(model);
                    }
                }
            }
            (id, models)
        })
        .filter(|(_, models)| !models.is_empty())
        .collect()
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
    settings_under(values, profile, "provider", &["kind"])
}

/// Every key under one table, the profile overlay second so it wins.
fn settings_under(
    values: &Provenanced,
    profile: &str,
    root: &str,
    skip: &[&str],
) -> orrery_ext_api::def::ProviderSettings {
    let mut settings = orrery_ext_api::def::ProviderSettings::new();
    let mut roots = vec![root.to_owned()];
    if !profile.is_empty() {
        // The overlay is applied second so it wins, which is the same
        // precedence `config explain` prints.
        roots.push(format!("profile.{profile}.{root}"));
    }
    for root in roots {
        let dotted = format!("{root}.");
        for key in values.keys_under(&root) {
            let Some(rest) = key.strip_prefix(&dotted) else {
                continue;
            };
            if skip.contains(&rest) {
                continue;
            }
            if let Some(value) = setting_text(values, key, rest) {
                settings = settings.with(snake_case(rest), value);
            }
        }
    }
    settings
}

/// A setting as the provider reads it: settings are strings, a boolean is
/// `true` or `false`, and a number is its digits. In a table a provider declares for itself (`compat`,
/// decision 0109) a list is comma-joined; at the top level it does not count,
/// because `models = [...]` and its like are the host's own.
fn setting_text(values: &Provenanced, key: &str, rest: &str) -> Option<String> {
    let slot = values.winner(key)?;
    if let Some(text) = slot.value.as_str() {
        return Some(text.to_owned());
    }
    if slot.value.is_bool() || slot.value.is_integer() || slot.value.is_float() {
        return Some(slot.value.to_string());
    }
    if !rest.contains('.') {
        return None;
    }
    let list = slot.value.as_array()?;
    let texts: Option<Vec<&str>> = list.iter().map(|v| v.as_str()).collect();
    Some(texts?.join(","))
}

/// `baseUrl` → `base_url`. Only the key itself: past the first dot is a table a
/// provider declares for itself, whose names are its own (a header's case, say).
fn snake_case(key: &str) -> String {
    let (key, nested) = key
        .split_once('.')
        .map_or((key, None), |(k, n)| (k, Some(n)));
    let mut out = String::with_capacity(key.len() + 2);
    for c in key.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    if let Some(nested) = nested {
        out.push('.');
        out.push_str(nested);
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
            // Cache hits, when the table says; else billed as input.
            let cached = values
                .int(&format!("{dotted}{model}.cachedPerMillion"))
                .and_then(|n| u64::try_from(n).ok());
            // A quoted key keeps its quotes in the dotted path; the model id is
            // what is inside them.
            let model = model.trim_matches('"').to_owned();
            table = table.with_cached(model.clone(), input, output, cached);
            seen.push(model);
        }
    }
    table
}

/// Every `[windows."<model>"] tokens` in force, profile overlay included
/// (decision 0070): `(model or prefix*, tokens)`, read off the key list the
/// way [`price_table`] is. A bad value never reaches here: `orrery-config`'s
/// validation refuses it, naming the key.
#[must_use]
pub fn window_table(values: &Provenanced, profile: &str) -> Vec<(String, u64)> {
    let mut roots = Vec::new();
    if !profile.is_empty() {
        roots.push(format!("profile.{profile}.windows"));
    }
    roots.push("windows".to_owned());

    let mut out: Vec<(String, u64)> = Vec::new();
    for root in roots {
        let dotted = format!("{root}.");
        for key in values.keys_under(&root) {
            let Some((model, "tokens")) =
                key.strip_prefix(&dotted).and_then(|r| r.rsplit_once('.'))
            else {
                continue;
            };
            let model = model.trim_matches('"');
            let tokens = values.int(key).and_then(|n| u64::try_from(n).ok());
            if let Some(tokens) = tokens.filter(|t| *t > 0)
                && !out.iter().any(|(m, _)| m == model)
            {
                out.push((model.to_owned(), tokens));
            }
        }
    }
    out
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

    /// A profile's limit holds, whichever way it and the one outside are written.
    #[test]
    fn a_profiles_dollars_win_over_micro_dollars_outside_it() {
        let limit = |text: &str| Keys::new(&values(text), "p").micro_usd("budget.max");
        let outside = "[budget]\nmaxMicroUsd = 9000000\n[profile.p.budget]\n";
        assert_eq!(limit(&format!("{outside}maxUsd = 1")), Some(1_000_000));
        assert_eq!(limit(outside), Some(9_000_000));
        assert_eq!(limit("[budget]\nmaxUsd = 0.0000001"), Some(1));
        assert_eq!(limit("[budget]\nmaxUsd = 1.1\nmaxMicroUsd = 5"), Some(5));
    }

    /// A number reaches a provider as its digits, as `config set` writes it.
    #[test]
    fn a_number_reaches_a_provider() {
        let vals = values(
            "[providers.ollama]\nkind = \"ollama\"\ncontextLength = 32768\n\
             [providers.ollama.options]\ntemperature = 0.5\n",
        );
        let all = configured_providers(&vals, "");
        let (_, settings) = all.iter().find(|(id, _)| id == "ollama").expect("set up");
        assert_eq!(settings.get("context_length"), Some("32768"));
        assert_eq!(settings.get("options.temperature"), Some("0.5"));
    }

    /// Decision 0109: a provider's own tables cross with their names and their
    /// values intact; the top level stays as it was.
    #[test]
    fn a_providers_own_tables_keep_their_names_and_their_values() {
        let vals = values(
            "[providers.work]\nkind = \"anthropic\"\nbaseUrl = \"https://g\"\n\
             models = [\"a\", \"b\"]\nretries = true\n\
             [providers.work.headers]\n\"Ocp-Apim-Subscription-Key\" = \"$KEY\"\n\
             [providers.work.compat]\ncache_control = false\n\"cache_control.ttl\" = true\n\
             \"thinking.type\" = \"adaptive\"\n\"anthropic-beta\" = [\"b1\", \"b2\"]\n\
             [providers.other]\nkind = \"anthropic\"\n[providers.other.compat]\n\"anthropic-beta\" = []\n",
        );
        let all = configured_providers(&vals, "");
        let settings = |id: &str| {
            all.iter()
                .find(|(name, _)| name == id)
                .map(|(_, s)| s.clone())
                .expect("set up")
        };
        let work = settings("work");
        assert_eq!(
            work.base_url(),
            Some("https://g"),
            "the key itself is snake-cased"
        );
        assert_eq!(work.get("headers.Ocp-Apim-Subscription-Key"), Some("$KEY"));
        // As the provider reads them: a dotted name's quotes come off there.
        let compat = orrery_ext_api::endpoint::entries(&work, "compat");
        let of = |name: &str| compat.iter().find(|(k, _)| k == name).map(|(_, v)| *v);
        assert_eq!(of("cache_control"), Some("false"));
        assert_eq!(of("cache_control.ttl"), Some("true"));
        assert_eq!(of("thinking.type"), Some("adaptive"));
        assert_eq!(of("anthropic-beta"), Some("b1,b2"));
        assert_eq!(
            work.get("models"),
            None,
            "the top level's lists are the host's"
        );
        assert_eq!(
            work.get("retries"),
            Some("true"),
            "a top-level boolean is a setting: `allowUsageCredits = true`"
        );
        assert_eq!(
            settings("other").get("compat.anthropic-beta"),
            Some(""),
            "an empty list is there, and says none"
        );
    }

    #[test]
    fn a_file_that_says_nothing_changes_nothing() {
        let base = KernelConfig::default();
        let out = kernel_config(&values(""), "", KernelConfig::default());
        assert_eq!(out.model, base.model);
        assert_eq!(out.budget, base.budget);
        assert_eq!(out.retry, base.retry);
        assert_eq!(out.max_output_tokens, DEFAULT_MAX_OUTPUT_TOKENS);
        assert!(out.prices.is_empty(), "and nothing is priced");
    }

    #[test]
    fn the_output_limit_is_the_models_unless_the_file_asks_for_less() {
        assert_eq!(output_limit(None, None), DEFAULT_MAX_OUTPUT_TOKENS);
        assert_eq!(
            output_limit(None, Some(64_000)),
            64_000,
            "the model's limit"
        );
        assert_eq!(
            output_limit(Some(8_000), Some(64_000)),
            8_000,
            "the file wins"
        );
        assert_eq!(
            output_limit(Some(100_000), Some(64_000)),
            64_000,
            "capped by the model"
        );
        assert_eq!(output_limit(Some(2_000), None), 2_000);
        assert_eq!(
            output_limit(Some(0), Some(0)),
            DEFAULT_MAX_OUTPUT_TOKENS,
            "zero is unset"
        );
        let out = kernel_config(
            &values("maxOutputTokens = 32000\n"),
            "",
            KernelConfig::default(),
        );
        assert_eq!(out.max_output_tokens, 32_000);
    }

    #[test]
    fn run_p_stops_at_200_passes_unless_a_layer_says() {
        assert_eq!(
            unattended_max_turns(&values(""), ""),
            Some(UNATTENDED_MAX_TURNS)
        );
        assert_eq!(
            unattended_max_turns(&values("[budget]\nmaxTurns = 5\n"), ""),
            None
        );
        assert_eq!(
            unattended_max_turns(&values("[budget]\nmaxTurns = 0\n"), ""),
            None,
            "0 written is unlimited on purpose"
        );
        let vals = values("[profile.long.budget]\nmaxTurns = 900\n");
        assert_eq!(unattended_max_turns(&vals, "long"), None);
        assert_eq!(unattended_max_turns(&vals, ""), Some(UNATTENDED_MAX_TURNS));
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

    /// Decision 0032 §3: a tool call waits 5 minutes unless `[budget]
    /// toolTimeoutMs` says otherwise, bare or under a profile.
    #[test]
    fn tool_timeout_is_five_minutes_unless_the_file_says() {
        let out = kernel_config(&values(""), "", KernelConfig::default());
        assert_eq!(out.tool_budget.wall_clock_ms, 300_000);
        assert_eq!(crate::default_tool_budget().wall_clock_ms, 300_000);

        let vals = values(
            "[budget]\ntoolTimeoutMs = 600000\n\
             [profile.quick.budget]\ntoolTimeoutMs = 5000\n",
        );
        let out = kernel_config(&vals, "", KernelConfig::default());
        assert_eq!(out.tool_budget.wall_clock_ms, 600_000);
        assert_eq!(
            out.tool_budget.output_bytes,
            KernelConfig::default().tool_budget.output_bytes
        );
        let quick = kernel_config(&vals, "quick", KernelConfig::default());
        assert_eq!(quick.tool_budget.wall_clock_ms, 5_000);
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

    /// Many providers set up, one in use: `[providers].default` picks, and
    /// the picked table's keys are its settings.
    #[test]
    fn the_providers_table_names_the_one_in_use() {
        let vals = values(
            "[providers]
default = \"otherco\"
             [providers.vendorco]
model = \"large\"
             [providers.otherco]
model = \"small\"
baseUrl = \"http://h:1/v1\"
",
        );
        let Some(crate::ProviderChoice::Named { id, settings }) = provider_choice(&vals, "") else {
            panic!("a provider is named")
        };
        assert_eq!(id, "otherco");
        assert_eq!(settings.model(), Some("small"));
        assert_eq!(settings.base_url(), Some("http://h:1/v1"));

        let set_up: Vec<String> = configured_providers(&vals, "")
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(
            set_up,
            ["vendorco", "otherco"],
            "in the order they were written"
        );
    }

    /// Set up but none in use is not a choice: the caller asks.
    #[test]
    fn providers_with_none_in_use_choose_nothing() {
        let vals = values(
            "[providers.vendorco]
model = \"large\"
",
        );
        assert!(provider_choice(&vals, "").is_none());
        assert_eq!(configured_providers(&vals, "").len(), 1);
    }

    /// The older single table still wins where both are written, and still
    /// counts as set up.
    #[test]
    fn the_single_provider_table_still_wins() {
        let vals = values(
            "[provider]
kind = \"vendorco\"
             [providers]
default = \"otherco\"
[providers.otherco]
model = \"m\"
",
        );
        assert!(matches!(
            provider_choice(&vals, ""),
            Some(crate::ProviderChoice::Named { ref id, .. }) if id == "vendorco"
        ));
        let set_up: Vec<String> = configured_providers(&vals, "")
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(set_up, ["otherco", "vendorco"]);
    }

    /// The model precedence the kernel runs on: a top-level `model =` beats
    /// the provider table's own key.
    #[test]
    fn a_top_level_model_beats_the_providers_own() {
        let vals = values(
            "model = \"override\"
[providers]
default = \"v\"
[providers.v]
model = \"own\"
",
        );
        let Some(crate::ProviderChoice::Named { settings, .. }) = provider_choice(&vals, "") else {
            panic!("a provider is named")
        };
        let base = KernelConfig {
            model: settings.model().unwrap().to_owned(),
            ..KernelConfig::default()
        };
        assert_eq!(kernel_config(&vals, "", base).model, "override");
    }

    #[test]
    fn windows_come_from_the_file_profile_first() {
        let vals = values(
            "[windows.\"claude-haiku-5-5\"]
tokens = 200000
             [windows.\"claude-*\"]
tokens = 500000
             [profile.small.windows.\"claude-haiku-5-5\"]
tokens = 100000
",
        );
        let plain = kernel_config(&vals, "", KernelConfig::default()).windows;
        assert!(
            plain.contains(&("claude-haiku-5-5".to_owned(), 200_000)),
            "{plain:?}"
        );
        assert!(
            plain.contains(&("claude-*".to_owned(), 500_000)),
            "{plain:?}"
        );
        let small = window_table(&vals, "small");
        assert_eq!(
            small[0],
            ("claude-haiku-5-5".to_owned(), 100_000),
            "the profile wins"
        );
        assert_eq!(small.len(), 2, "{small:?}");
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
