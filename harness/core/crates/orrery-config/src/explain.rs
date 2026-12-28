//! `config explain <key>` — where did this value come from?
//!
//! The answer is only worth anything if it also names what it beat. A key set
//! in two layers has a winner and a shadowed value, and printing the winner
//! alone is how somebody spends an afternoon editing a file that is not in
//! force.
//!
//! The CLI surface is plan 17's; this is the answer it prints.

use std::fmt;

use crate::provenance::{Fold, Origin, Provenanced, Slot};

/// Whether a key holds a secret: a provider's `apiKey` (decision 0003).
#[must_use]
pub fn is_secret_key(key: &str) -> bool {
    key.rsplit('.').next() == Some("apiKey") || is_provider_table_value(key)
}

/// A value under a provider's `headers` or `query`, which can be a secret
/// (decision 0109 §8): `providers.<name>.headers.<h>`, `provider.query.<q>`, and
/// the same under a profile.
fn is_provider_table_value(key: &str) -> bool {
    let parts: Vec<&str> = key.split('.').collect();
    let table = |i: usize| {
        parts
            .get(i)
            .is_some_and(|p| matches!(*p, "headers" | "query"))
    };
    parts.iter().enumerate().any(|(i, part)| match *part {
        "providers" => table(i + 2) && parts.len() > i + 3,
        "provider" => table(i + 1) && parts.len() > i + 2,
        _ => false,
    })
}

/// A value as it may be printed: a literal secret is `••••`; a `$VAR`
/// reference is only a name, and shown as written.
fn shown(key: &str, value: &toml::Value) -> toml::Value {
    match value.as_str() {
        Some(s)
            if (is_secret_key(key) || crate::profile::is_env_key(key)) && !s.starts_with('$') =>
        {
            toml::Value::String("••••".to_owned())
        }
        _ => value.clone(),
    }
}

/// One layer's contribution to a key.
#[derive(Clone, Debug, PartialEq)]
pub struct Contribution {
    /// The dotted key this value was read from.
    ///
    /// The same as [`Explanation::resolved_from`] for an ordinary scalar, and
    /// **not** the same when the key asked about names a table: `permissions`
    /// answers with `permissions.deny`, `profile.fast.permissions.read`, and so
    /// on, one contribution per leaf. Without it a table's answer would print
    /// every leaf under the name of the table.
    pub from: String,
    /// The value, as written.
    pub value: toml::Value,
    /// Where it was written.
    pub origin: Origin,
    /// Whether it is in force.
    pub in_force: bool,
}

/// Where a key's value came from, and what it beat.
#[derive(Clone, Debug, PartialEq)]
pub struct Explanation {
    /// The key asked about.
    pub key: String,
    /// The key actually read.
    ///
    /// The same as [`key`](Self::key) unless a profile overlay answered: with
    /// `--profile review` and `model` set under `[profile.review]`, this is
    /// `profile.review.model`. Naming it is the difference between an answer
    /// and a riddle — the person asked about `model` and the value they are
    /// looking at is not written next to that word anywhere.
    pub resolved_from: String,
    /// How it folds: closest-wins, or a union.
    pub fold: Fold,
    /// Every layer that set it, winner first.
    pub contributions: Vec<Contribution>,
    /// Why what is written does not count ([`crate::keys::unused`]).
    pub unused: Option<String>,
}

impl Explanation {
    /// The contribution in force, if anything set the key.
    #[must_use]
    pub fn winner(&self) -> Option<&Contribution> {
        self.contributions.iter().find(|c| c.in_force)
    }

    /// The contributions a closer layer shadowed.
    #[must_use]
    pub fn shadowed(&self) -> Vec<&Contribution> {
        self.contributions.iter().filter(|c| !c.in_force).collect()
    }

    /// Whether anything set it at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.contributions.is_empty()
    }
}

impl fmt::Display for Explanation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.contributions.is_empty() {
            write!(f, "{}: not set in any layer", self.key)?;
        }
        for (i, c) in self.contributions.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            let layer = format!("{:?}", c.origin.layer).to_lowercase();
            let key = &c.from;
            // The types of a masked secret and of the secret are the same.
            if !counts(key, &c.value) {
                write!(f, "{key} = {} — {layer}, {} — not used", c.value, c.origin)?;
            } else if c.in_force {
                let word = match self.fold {
                    Fold::Union => "in force (union)",
                    Fold::Override => "in force",
                };
                write!(f, "{key} = {} — {layer}, {} — {word}", c.value, c.origin)?;
            } else {
                write!(f, "{key} = {} — {layer}, {} — shadowed", c.value, c.origin)?;
            }
        }
        match &self.unused {
            Some(why) => write!(f, "\n{why}"),
            None => Ok(()),
        }
    }
}

/// A key as typed, spelt the way the merge stores it: `windows."m".tokens`
/// and `windows.m.tokens` are one key; only a segment with a dot in it keeps
/// its quotes.
fn canonical(key: &str) -> String {
    crate::provenance::join(&parts_of(key))
}

pub(crate) fn parts_of(key: &str) -> Vec<String> {
    let (mut parts, mut part, mut quoted) = (Vec::new(), String::new(), false);
    for c in key.chars() {
        match c {
            '"' => quoted = !quoted,
            '.' if !quoted => parts.push(std::mem::take(&mut part)),
            c => part.push(c),
        }
    }
    parts.push(part);
    parts
}

/// Why the value in force at `key` does not count; with none, whether anything
/// would read the key, or one under it.
fn unused(values: &Provenanced, key: &str) -> Option<String> {
    let path = parts_of(key);
    if let Some(slot) = values.winner(key) {
        return crate::keys::unused(&path, &slot.value);
    }
    if crate::keys::kind(&path).is_some() {
        return None;
    }
    crate::keys::unused(&path, &toml::Value::Table(toml::Table::new())).or_else(|| {
        values
            .keys_under(key)
            .into_iter()
            .find_map(|k| crate::keys::unused(&parts_of(k), &values.winner(k)?.value))
    })
}

/// Explain one key.
#[must_use]
pub fn explain(values: &Provenanced, key: &str) -> Explanation {
    let key = &canonical(key);
    let fold = values.fold(key).unwrap_or(Fold::Override);
    Explanation {
        key: key.to_owned(),
        resolved_from: key.to_owned(),
        fold,
        contributions: contributions_or_leaves(values, key, fold),
        unused: unused(values, key),
    }
}

/// Explain one key **as a profile sees it**.
///
/// A profile is an overlay, so `--profile review` asking about `model` is
/// asking about `profile.review.model` *and* about `model`, in that order. A
/// bare key that a profile overrode is still printed, as shadowed: naming only
/// the winner is how somebody spends an afternoon editing a file that is not in
/// force, and that reasoning does not stop being true one key deeper.
///
/// A key that already names a profile explicitly — `profile.review.model` — is
/// left exactly as it was typed, so the raw dotted path keeps working.
#[must_use]
pub fn explain_in(values: &Provenanced, key: &str, profile: Option<&str>) -> Explanation {
    let key = &canonical(key);
    let Some(profile) = profile.filter(|p| !p.is_empty()) else {
        return explain(values, key);
    };
    if key.starts_with("profile.") {
        return explain(values, key);
    }
    let overlaid = format!("profile.{profile}.{key}");
    let fold = values
        .fold(&overlaid)
        .or_else(|| values.fold(key))
        .unwrap_or(Fold::Override);
    let mut from_profile = contributions_or_leaves(values, &overlaid, fold);
    if from_profile.is_empty() {
        // Nothing under the profile: the bare key is the whole answer, and the
        // key it was read from is the one that was typed.
        return explain(values, key);
    }
    // Everything the overlay beat, which under an override is all of it.
    let mut beaten = contributions_or_leaves(values, key, fold);
    let why = unused(values, &overlaid);
    // A value of the wrong type under the profile is passed over: the bare key
    // runs. A list is not: its reader takes the closest key, whatever it holds.
    let list = crate::keys::kind(&parts_of(&overlaid)) == Some(crate::keys::Kind::Texts);
    if why.is_some() && !list && values.winner(&overlaid).is_some() && !beaten.is_empty() {
        from_profile.extend(beaten);
        return Explanation {
            unused: why,
            key: key.to_owned(),
            resolved_from: key.to_owned(),
            fold,
            contributions: from_profile,
        };
    }
    if fold == Fold::Override {
        for c in &mut beaten {
            c.in_force = false;
        }
    }
    from_profile.extend(beaten);
    Explanation {
        unused: why,
        key: key.to_owned(),
        resolved_from: overlaid,
        fold,
        contributions: from_profile,
    }
}

/// Whether a contribution counts: its value is one the reader of the key takes.
fn counts(key: &str, value: &toml::Value) -> bool {
    crate::keys::unused(&parts_of(key), value).is_none()
}

/// Every layer that set one key, winner first.
fn contributions(values: &Provenanced, key: &str, fold: Fold) -> Vec<Contribution> {
    values
        .all(key)
        .iter()
        .enumerate()
        .map(|(i, slot): (usize, &Slot)| Contribution {
            from: key.to_owned(),
            value: shown(key, &slot.value),
            origin: slot.origin.clone(),
            // Under a union every layer stays in force; under an override only
            // the closest does.
            in_force: counts(key, &slot.value) && (fold == Fold::Union || i == 0),
        })
        .collect()
}

/// The same, for a key that names a **table** rather than a value.
///
/// `permissions` is not a leaf anywhere: what a layer writes is
/// `permissions.deny`, and what a profile writes is
/// `profile.fast.permissions.read`. Asking the explainer for the table got
/// "not set in any layer" — under `--profile fast` (`read = true`) and under
/// `--profile careful` (`read = false`) alike — while `permissions explain`
/// and the turn itself both enforced the shorthand. An explanation that
/// contradicts the rule set in force is worse than no explanation, so a table
/// answers with its leaves.
fn leaves(values: &Provenanced, prefix: &str) -> Vec<Contribution> {
    let mut out = Vec::new();
    for key in values.keys_under(prefix) {
        let fold = values.fold(key).unwrap_or(Fold::Override);
        out.extend(contributions(values, key, fold));
    }
    out
}

/// A key's own contributions, or — when it names a table — its leaves'.
fn contributions_or_leaves(values: &Provenanced, key: &str, fold: Fold) -> Vec<Contribution> {
    let own = contributions(values, key, fold);
    if own.is_empty() {
        leaves(values, key)
    } else {
        own
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_proto::Layer;

    use crate::layer::LayerFile;

    /// Decision 0109 §8: what `config explain` prints masks a provider's table
    /// values as it masks `apiKey`, and only those.
    #[test]
    fn a_providers_headers_and_query_count_as_secret() {
        for key in [
            "providers.anthropic.apiKey",
            "providers.work.headers.X-Key",
            "providers.work.query.subscription-key",
            "provider.headers.X-Key",
            "profile.p.providers.work.headers.X-Key",
        ] {
            assert!(is_secret_key(key), "{key}");
        }
        for key in [
            "providers.work.baseUrl",
            "providers.work.compat.cache_control",
            "providers.headers.model",
            "mcp_servers.gh.url",
        ] {
            assert!(!is_secret_key(key), "{key}");
        }
    }

    fn values(files: &[LayerFile]) -> Provenanced {
        crate::merge::merge(files)
            .expect("the fixture parses")
            .values
    }

    /// Decision 0070: `config explain windows."<model>".tokens` names where a
    /// window came from, quoted or not.
    #[test]
    fn a_window_is_explained_with_or_without_quotes() {
        let vals = values(&[LayerFile::new(
            Layer::User,
            "config.toml",
            "[windows.\"claude-haiku-5-5\"]
tokens = 200000
[windows.\"m-1.5\"]
tokens = 9
",
        )]);
        for key in [
            "windows.\"claude-haiku-5-5\".tokens",
            "windows.claude-haiku-5-5.tokens",
        ] {
            let e = explain(&vals, key);
            assert_eq!(e.winner().map(|c| c.origin.line), Some(2), "{key}: {e}");
        }
        assert!(
            explain(&vals, "windows.\"m-1.5\".tokens")
                .winner()
                .is_some()
        );
    }

    #[test]
    fn a_literal_key_is_masked_and_a_variable_is_shown() {
        let vals = values(&[LayerFile::new(
            Layer::User,
            "user.toml",
            "[providers.a]\napiKey = \"sk-secret\"\n[providers.b]\napiKey = \"$B_KEY\"\n",
        )]);
        let a = explain(&vals, "providers.a.apiKey");
        assert_eq!(a.winner().unwrap().value.as_str(), Some("••••"));
        assert!(!a.to_string().contains("sk-secret"), "{a}");
        let b = explain(&vals, "providers.b.apiKey");
        assert_eq!(b.winner().unwrap().value.as_str(), Some("$B_KEY"));
    }

    #[test]
    fn prints_value_layer_and_file() {
        let vals = values(&[
            LayerFile::new(Layer::User, "user.toml", "model = \"sonnet\"\n"),
            LayerFile::new(
                Layer::Project,
                "project.toml",
                "# a comment\nmodel = \"qwen\"\n",
            ),
        ]);
        let explained = explain(&vals, "model");

        let winner = explained.winner().expect("something is in force");
        assert_eq!(winner.value.as_str(), Some("qwen"));
        assert_eq!(winner.origin.layer, Layer::Project);
        assert_eq!(winner.origin.line, 2);

        let shadowed = explained.shadowed();
        assert_eq!(shadowed.len(), 1, "the loser is named too");
        assert_eq!(shadowed[0].value.as_str(), Some("sonnet"));
        assert_eq!(shadowed[0].origin.layer, Layer::User);

        let printed = explained.to_string();
        assert!(printed.contains("project.toml:2"), "{printed}");
        assert!(printed.contains("in force"), "{printed}");
        assert!(printed.contains("user.toml:1"), "{printed}");
        assert!(printed.contains("shadowed"), "{printed}");
    }

    #[test]
    fn a_union_key_has_no_loser() {
        let vals = values(&[
            LayerFile::new(
                Layer::Managed,
                "managed.toml",
                "[permissions]\ndeny = [\"creds(*)\"]\n",
            ),
            LayerFile::new(
                Layer::User,
                "user.toml",
                "[permissions]\ndeny = [\"net(domain: *)\"]\n",
            ),
        ]);
        let explained = explain(&vals, "permissions.deny");
        assert_eq!(explained.fold, Fold::Union);
        assert!(
            explained.shadowed().is_empty(),
            "deny is a union: {explained}"
        );
        assert_eq!(explained.contributions.len(), 2);
        assert!(explained.to_string().contains("union"));
    }

    /// Round 5: a profile is an overlay, and `explain_in` reads it.
    #[test]
    fn a_profile_overlay_wins_and_names_the_key_it_read() {
        let vals = values(&[LayerFile::new(
            Layer::User,
            "user.toml",
            "model = \"sonnet\"
[profile.review]
model = \"review-model\"
",
        )]);

        let explained = explain_in(&vals, "model", Some("review"));
        assert_eq!(explained.resolved_from, "profile.review.model");
        let winner = explained.winner().expect("the overlay is in force");
        assert_eq!(winner.value.as_str(), Some("review-model"));
        let shadowed = explained.shadowed();
        assert_eq!(
            shadowed.len(),
            1,
            "the bare key is still named: {explained}"
        );
        assert_eq!(shadowed[0].value.as_str(), Some("sonnet"));

        // A profile that sets nothing falls through to the bare key.
        let plain = explain_in(&vals, "model", Some("other"));
        assert_eq!(plain.resolved_from, "model");
        assert_eq!(
            plain.winner().and_then(|c| c.value.as_str()),
            Some("sonnet")
        );

        // And an explicit dotted path is left exactly as typed.
        let raw = explain_in(&vals, "profile.review.model", Some("review"));
        assert_eq!(raw.resolved_from, "profile.review.model");
        assert_eq!(raw.contributions.len(), 1);
    }

    #[test]
    fn a_key_nobody_set_says_so() {
        let explained = explain(&Provenanced::new(), "model");
        assert!(explained.is_empty());
        assert_eq!(explained.to_string(), "model: not set in any layer");
    }
}
