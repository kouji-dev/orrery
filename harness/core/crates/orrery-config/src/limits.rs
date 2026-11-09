//! `[limits]` and `extensions.<id>.maxUsd`: the bounds an extension runs under (decision 0077).
//!
//! Every bound is a key with a default. A managed layer is a ceiling: a closer
//! layer may lower a limit, never raise it past the managed value (the rule
//! `consent` follows in `profile.rs`). Every bad value is refused at start with
//! its file and line.

use std::collections::BTreeMap;

use orrery_proto::Layer;

use crate::error::ConfigError;
use crate::provenance::{Provenanced, Slot, join};

/// The interceptor phases, each with its single-answer deadline in milliseconds
/// (decision 0077). Every other phase name is refused.
pub const INTERCEPTOR_PHASES: [(&str, u64); 6] = [
    ("tool.before", 1000),
    ("tool.after", 2000),
    ("context.build", 2000),
    ("context.top", 2000),
    ("memory.recall", 2000),
    ("provider.before", 1000),
];

/// The `[limits]` keys that take one value, rather than one per phase.
const SCALARS: [&str; 12] = [
    "extensionRuns",
    "holdMs",
    "interceptorsPerPhase",
    "inFlight",
    "modelCalls",
    "componentBytes",
    "dataBytes",
    "dataUpdatesPerSec",
    "feedBytes",
    "feedRows",
    "feedEverySecs",
    "rulesPerExtension",
];

/// What a `maxUsd` must be, in a refusal.
const USD_WANT: &str = "a number of dollars, zero or more";

/// The `[limits]` tables keyed by phase.
const PHASE_TABLES: [&str; 2] = ["interceptorMs", "phaseMs"];

/// The bounds in force. Read once at start; a run uses these numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    /// `limits.extensionRuns`: runs an extension starts with no person's input in between.
    pub extension_runs: u64,
    /// `limits.holdMs`: how long an extension's hold may keep a run alive.
    pub hold_ms: u64,
    /// `limits.interceptorsPerPhase`: interceptors from processes on one phase.
    pub interceptors_per_phase: u64,
    /// `limits.inFlight`: requests one extension has in flight.
    pub in_flight: u64,
    /// `limits.modelCalls`: model calls one extension makes in a turn.
    pub model_calls: u64,
    /// `limits.componentBytes`: serialized size of one component structure, in bytes.
    /// A structure over this is refused when declared or shown, naming the size and
    /// the key. Never 0 (refused at start); a managed layer can only lower it.
    pub component_bytes: u64,
    /// `limits.dataBytes`: serialized size of one instance's data, in bytes. An update
    /// that would take the data over this is refused and the last good data stays drawn.
    /// Never 0 (refused at start); a managed layer can only lower it.
    pub data_bytes: u64,
    /// `limits.dataUpdatesPerSec`: data updates one instance may apply per second. Updates
    /// beyond the rate are coalesced into the next allowed one, not dropped: the last value
    /// wins. Never 0 (refused at start, since 0 would coalesce every update forever); a
    /// managed layer can only lower it. No upper bound is checked here.
    pub data_updates_per_sec: u64,
    /// `limits.feedBytes`: the most bytes one fetch or read of a mod's feed
    /// takes (decision 0124 §6); a bigger answer is an error, its last rows kept.
    pub feed_bytes: u64,
    /// `limits.feedRows`: the most rows a feed keeps, after its own `limit`.
    pub feed_rows: u64,
    /// `limits.feedEverySecs`: the least seconds between two fetches of a
    /// remote feed. Never under 15 (decision 0124 §6); `localhost` takes 3.
    pub feed_every_secs: u64,
    /// `limits.rulesPerExtension`: the most rules (`on`) one extension's mods
    /// hold together; more are refused at load.
    pub rules_per_extension: u64,
    /// `limits.interceptorMs.<phase>`: one interceptor's answer, per phase.
    pub interceptor_ms: BTreeMap<String, u64>,
    /// `limits.phaseMs.<phase>`: all of a phase's interceptors together, per phase.
    pub phase_ms: BTreeMap<String, u64>,
}

impl Default for Limits {
    fn default() -> Self {
        let interceptor_ms: BTreeMap<String, u64> = INTERCEPTOR_PHASES
            .iter()
            .map(|(phase, ms)| ((*phase).to_owned(), *ms))
            .collect();
        Self {
            extension_runs: 3,
            hold_ms: 600_000,
            interceptors_per_phase: 8,
            in_flight: 16,
            model_calls: 8,
            component_bytes: 65_536,
            data_bytes: 262_144,
            data_updates_per_sec: 10,
            feed_bytes: 1_048_576,
            feed_rows: 500,
            feed_every_secs: 15,
            rules_per_extension: 32,
            phase_ms: interceptor_ms
                .iter()
                .map(|(p, ms)| (p.clone(), 3 * ms))
                .collect(),
            interceptor_ms,
        }
    }
}

/// Read `[limits]` from the merged layers, refusing a bad value or key.
///
/// `phaseMs.<phase>` defaults to three times the effective `interceptorMs.<phase>`,
/// so lowering one deadline lowers the phase total with it.
///
/// # Errors
///
/// When a key is not a limit, a phase is not an interceptor phase, or a value is
/// not a positive whole number. Each names the file and the line.
pub fn read(values: &Provenanced) -> Result<Limits, ConfigError> {
    check_keys(values)?;
    let mut out = Limits::default();
    let positive = "a positive whole number";
    if let Some(n) = in_force(values, "limits.extensionRuns", positive_int, positive)? {
        out.extension_runs = n;
    }
    if let Some(n) = in_force(values, "limits.holdMs", positive_int, positive)? {
        out.hold_ms = n;
    }
    if let Some(n) = in_force(
        values,
        "limits.interceptorsPerPhase",
        positive_int,
        positive,
    )? {
        out.interceptors_per_phase = n;
    }
    if let Some(n) = in_force(values, "limits.inFlight", positive_int, positive)? {
        out.in_flight = n;
    }
    if let Some(n) = in_force(values, "limits.modelCalls", positive_int, positive)? {
        out.model_calls = n;
    }
    if let Some(n) = in_force(values, "limits.componentBytes", positive_int, positive)? {
        out.component_bytes = n;
    }
    if let Some(n) = in_force(values, "limits.dataBytes", positive_int, positive)? {
        out.data_bytes = n;
    }
    if let Some(n) = in_force(values, "limits.dataUpdatesPerSec", positive_int, positive)? {
        out.data_updates_per_sec = n;
    }
    if let Some(n) = in_force(values, "limits.feedBytes", positive_int, positive)? {
        out.feed_bytes = n;
    }
    if let Some(n) = in_force(values, "limits.feedRows", positive_int, positive)? {
        out.feed_rows = n;
    }
    if let Some(n) = in_force(values, "limits.feedEverySecs", positive_int, positive)? {
        // Never under the floor: a lower value would poll a remote host too often.
        out.feed_every_secs = n.max(15);
    }
    if let Some(n) = in_force(values, "limits.rulesPerExtension", positive_int, positive)? {
        out.rules_per_extension = n;
    }
    for (phase, _) in INTERCEPTOR_PHASES {
        if let Some(ms) = in_force(
            values,
            &phase_key("interceptorMs", phase),
            positive_int,
            positive,
        )? {
            out.interceptor_ms.insert(phase.to_owned(), ms);
        }
    }
    for (phase, _) in INTERCEPTOR_PHASES {
        let key = phase_key("phaseMs", phase);
        let default = 3 * out.interceptor_ms[phase];
        let ms = in_force(values, &key, positive_int, positive)?.unwrap_or(default);
        out.phase_ms.insert(phase.to_owned(), ms);
    }
    // Checked here so a bad `extensions.<id>.maxUsd` fails at start, not on first use.
    for key in values.keys_under("extensions") {
        if key.ends_with(".maxUsd") {
            in_force(values, key, usd_micro, USD_WANT)?;
        }
    }
    Ok(out)
}

/// `extensions.<id>.maxUsd` in micro-USD: what that extension may spend when no
/// run pays. `None` is no limit (decision 0077).
///
/// # Errors
///
/// When the value is not a finite, non-negative number of dollars.
pub fn extension_max_micro_usd(values: &Provenanced, id: &str) -> Result<Option<u64>, ConfigError> {
    let key = join(&["extensions".to_owned(), id.to_owned(), "maxUsd".to_owned()]);
    in_force(values, &key, usd_micro, USD_WANT)
}

/// The key for one phase of a `[limits]` table; the phase's dot is quoted, as
/// `join` quotes every segment that contains one.
fn phase_key(table: &str, phase: &str) -> String {
    join(&["limits".to_owned(), table.to_owned(), phase.to_owned()])
}

/// The value in force for `key`: the winning slot, lowered by any managed slot.
/// Every slot is parsed, so a bad value that a closer layer shadows still fails.
fn in_force<T: Ord + Copy>(
    values: &Provenanced,
    key: &str,
    parse: impl Fn(&Slot) -> Option<T>,
    want: &str,
) -> Result<Option<T>, ConfigError> {
    let mut lowest: Option<T> = None;
    for (index, slot) in values.all(key).iter().enumerate() {
        let Some(n) = parse(slot) else {
            return Err(ConfigError::invalid(
                &slot.origin.file,
                slot.origin.line,
                format!("`{key}` must be {want}, got {}", slot.value),
            ));
        };
        if index == 0 || slot.origin.layer == Layer::Managed {
            lowest = Some(lowest.map_or(n, |m| m.min(n)));
        }
    }
    Ok(lowest)
}

fn positive_int(slot: &Slot) -> Option<u64> {
    slot.value
        .as_integer()
        .and_then(|n| u64::try_from(n).ok())
        .filter(|n| *n > 0)
}

/// Dollars as the exact micro-USD form `[budget]` uses (decision 0029).
fn usd_micro(slot: &Slot) -> Option<u64> {
    let usd = slot
        .value
        .as_float()
        .or_else(|| slot.value.as_integer().map(|i| i as f64))?;
    (usd.is_finite() && usd >= 0.0).then(|| (usd * 1_000_000.0).round() as u64)
}

/// Every `[limits]` key must be one of the known ones, and a misspelt one names
/// the valid keys (or phases) there are.
fn check_keys(values: &Provenanced) -> Result<(), ConfigError> {
    let phases: Vec<&str> = INTERCEPTOR_PHASES.iter().map(|(p, _)| *p).collect();
    for key in values.keys_under("limits") {
        let rest = key.strip_prefix("limits.").unwrap_or(key);
        let (table, phase) = match rest.split_once('.') {
            Some((table, phase)) => (table, Some(phase.trim_matches('"'))),
            None => (rest, None),
        };
        let problem = match phase {
            None if SCALARS.contains(&table) => continue,
            Some(p) if PHASE_TABLES.contains(&table) && phases.contains(&p) => continue,
            Some(p) if PHASE_TABLES.contains(&table) => format!(
                "`{p}` is not an interceptor phase: expected one of {}",
                phases.join(", ")
            ),
            _ => format!(
                "`{rest}` is not a limit: expected one of {}, or `interceptorMs.<phase>` / `phaseMs.<phase>`",
                SCALARS.join(", ")
            ),
        };
        let Some(slot) = values.winner(key) else {
            continue;
        };
        return Err(ConfigError::invalid(
            &slot.origin.file,
            slot.origin.line,
            problem,
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layer::LayerFile;

    fn values(files: &[LayerFile]) -> Provenanced {
        crate::merge::merge(files)
            .expect("the fixture parses")
            .values
    }

    #[test]
    fn defaults_match_the_decision() {
        let limits = read(&values(&[])).expect("no [limits] is the default");
        assert_eq!(limits, Limits::default());
        assert_eq!(limits.extension_runs, 3);
        assert_eq!(limits.hold_ms, 600_000);
        assert_eq!(limits.interceptors_per_phase, 8);
        assert_eq!(limits.in_flight, 16);
        assert_eq!(limits.model_calls, 8);
        assert_eq!(limits.component_bytes, 65_536);
        assert_eq!(limits.data_bytes, 262_144);
        assert_eq!(limits.data_updates_per_sec, 10);
        assert_eq!(limits.interceptor_ms["tool.before"], 1000);
        assert_eq!(limits.interceptor_ms["tool.after"], 2000);
        assert_eq!(limits.interceptor_ms["context.build"], 2000);
        assert_eq!(limits.interceptor_ms["memory.recall"], 2000);
        assert_eq!(limits.interceptor_ms["provider.before"], 1000);
        assert_eq!(limits.phase_ms["tool.before"], 3000);
        assert_eq!(limits.phase_ms["provider.before"], 3000);
    }

    #[test]
    fn a_closer_layer_overrides_and_phase_total_follows_the_single_deadline() {
        let text = "[limits]\nholdMs = 5000\ninFlight = 4\n\n[limits.interceptorMs]\n\"tool.before\" = 250\n";
        let limits = read(&values(&[LayerFile::new(Layer::User, "config.toml", text)])).unwrap();
        assert_eq!(limits.hold_ms, 5000);
        assert_eq!(limits.in_flight, 4);
        assert_eq!(limits.interceptor_ms["tool.before"], 250);
        assert_eq!(limits.phase_ms["tool.before"], 750);
        assert_eq!(limits.phase_ms["tool.after"], 6000);
    }

    #[test]
    fn a_managed_layer_only_lowers() {
        let managed = "[limits]\nmodelCalls = 2\nholdMs = 9000000\n";
        let user = "[limits]\nmodelCalls = 50\nholdMs = 1000\n";
        let vals = values(&[
            LayerFile::new(Layer::Managed, "managed.toml", managed),
            LayerFile::new(Layer::User, "config.toml", user),
        ]);
        let limits = read(&vals).unwrap();
        assert_eq!(limits.model_calls, 2, "the user cannot raise past managed");
        assert_eq!(limits.hold_ms, 1000, "a closer lower value still applies");
    }

    #[test]
    fn the_component_and_data_keys_override_their_defaults() {
        let text = "[limits]\ncomponentBytes = 1024\ndataBytes = 4096\ndataUpdatesPerSec = 2\n";
        let limits = read(&values(&[LayerFile::new(Layer::User, "config.toml", text)])).unwrap();
        assert_eq!(limits.component_bytes, 1024);
        assert_eq!(limits.data_bytes, 4096);
        assert_eq!(limits.data_updates_per_sec, 2);
    }

    #[test]
    fn a_managed_layer_caps_the_component_and_data_keys() {
        let managed = "[limits]\ncomponentBytes = 2048\ndataBytes = 8192\ndataUpdatesPerSec = 1\n";
        let user =
            "[limits]\ncomponentBytes = 999999\ndataBytes = 999999\ndataUpdatesPerSec = 500\n";
        let vals = values(&[
            LayerFile::new(Layer::Managed, "managed.toml", managed),
            LayerFile::new(Layer::User, "config.toml", user),
        ]);
        let limits = read(&vals).unwrap();
        assert_eq!(
            limits.component_bytes, 2048,
            "the user cannot raise past managed"
        );
        assert_eq!(
            limits.data_bytes, 8192,
            "the user cannot raise past managed"
        );
        assert_eq!(
            limits.data_updates_per_sec, 1,
            "the user cannot raise past managed"
        );
    }

    #[test]
    fn a_zero_component_or_data_key_is_refused_with_its_line() {
        for (key, text) in [
            ("componentBytes", "[limits]\ncomponentBytes = 0\n"),
            ("dataBytes", "[limits]\ndataBytes = 0\n"),
            ("dataUpdatesPerSec", "[limits]\ndataUpdatesPerSec = 0\n"),
        ] {
            let vals = values(&[LayerFile::new(Layer::User, "config.toml", text)]);
            let err = read(&vals).expect_err("zero is refused");
            let said = err.to_string();
            assert!(said.contains(&format!("limits.{key}")), "{said}");
            assert!(
                said.contains("config.toml") && err.line() == Some(2),
                "{said}"
            );
            assert!(said.contains("a positive whole number"), "{said}");
        }
    }

    #[test]
    fn a_bad_value_names_the_key_file_and_line() {
        for text in [
            "[limits]\nholdMs = 0\n",
            "[limits]\nholdMs = -5\n",
            "[limits]\ninFlight = \"many\"\n",
        ] {
            let vals = values(&[LayerFile::new(Layer::User, "config.toml", text)]);
            let err = read(&vals).expect_err("a non-positive or non-integer value is refused");
            let said = err.to_string();
            assert!(
                said.contains("config.toml") && err.line() == Some(2),
                "{said}"
            );
            assert!(
                said.contains("limits.holdMs") || said.contains("limits.inFlight"),
                "{said}"
            );
            assert!(said.contains("a positive whole number"), "{said}");
        }
    }

    #[test]
    fn an_unknown_phase_names_the_key_and_the_valid_phases() {
        let text = "[limits.interceptorMs]\n\"tool.befor\" = 500\n";
        let vals = values(&[LayerFile::new(Layer::User, "config.toml", text)]);
        let said = read(&vals).expect_err("a misspelt phase fails").to_string();
        assert!(said.contains("tool.befor"), "{said}");
        assert!(
            said.contains("tool.before, tool.after, context.build, context.top, memory.recall, provider.before"),
            "{said}"
        );
    }

    #[test]
    fn an_unknown_limit_names_the_valid_ones() {
        let text = "[limits]\ninflight = 4\n";
        let vals = values(&[LayerFile::new(Layer::User, "config.toml", text)]);
        let said = read(&vals).expect_err("a misspelt limit fails").to_string();
        assert!(
            said.contains("`inflight`") && said.contains("inFlight"),
            "{said}"
        );
    }

    #[test]
    fn max_usd_is_none_unless_set_and_refuses_a_negative() {
        let none = values(&[]);
        assert_eq!(
            extension_max_micro_usd(&none, "myteam.architect").unwrap(),
            None
        );

        let set = "[extensions.\"myteam.architect\"]\nmaxUsd = 2.5\n";
        let vals = values(&[LayerFile::new(Layer::User, "config.toml", set)]);
        assert_eq!(
            extension_max_micro_usd(&vals, "myteam.architect").unwrap(),
            Some(2_500_000)
        );

        let bad = "[extensions.review]\nmaxUsd = -1\n";
        let vals = values(&[LayerFile::new(Layer::User, "config.toml", bad)]);
        let said = extension_max_micro_usd(&vals, "review")
            .expect_err("negative is refused")
            .to_string();
        assert!(
            said.contains("maxUsd") && said.contains("config.toml"),
            "{said}"
        );
    }
}
