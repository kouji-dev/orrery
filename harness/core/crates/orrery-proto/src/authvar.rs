//! The environment a credential can arrive in, named by whoever reads it.
//!
//! # What this replaces
//!
//! `EnvCredStore::var` derived the variable from the grant:
//! `anthropic` → `ANTHROPIC_API_KEY`. That works for exactly the providers
//! whose vendor happened to follow the convention, and silently fails for
//! every other one. A provider whose key is `GOOGLE_APPLICATION_CREDENTIALS`,
//! `AZURE_OPENAI_KEY` or `GOOGLE_API_KEY` was **unreachable from the
//! environment** — not awkward, unreachable, because nothing anywhere could
//! say so.
//!
//! It also made the grant name load-bearing in a way nobody could see: rename
//! the grant and you silently retarget the variable.
//!
//! So the provider declares what it reads. Core keeps the mechanism — look
//! these up, in order, and stop at the first that answers — and holds no
//! opinion about what they are called.
//!
//! # Why this lives in `orrery-proto`
//!
//! It is named by `orrery-provider` (on an `AuthMethod`) and read by
//! `orrery-ext-api` (in the credential store). Neither depends on the other;
//! this is the crate they share.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md`, task E1.

use serde::{Deserialize, Serialize};

/// One environment variable a credential may arrive in.
///
/// `&'static str` throughout, so a provider declares its set as a `const` and
/// nothing allocates to answer "where does this key come from".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AuthVar {
    /// The variable itself: `GEMINI_API_KEY`, `GOOGLE_APPLICATION_CREDENTIALS`.
    pub name: &'static str,
    /// Which part of the credential this carries.
    ///
    /// Empty means *the credential*, stored under the grant itself. A
    /// non-empty key is stored under `<grant>.<key>`, which is how a provider
    /// needing several values — a project **and** a location **and** a
    /// credentials file — holds them without inventing a second grant.
    pub key: &'static str,
    /// Whether the provider cannot work without it.
    ///
    /// A provider may declare several variables and need only one of them; the
    /// store stops at the first that answers either way, and this is what
    /// tells a person which absence is worth reporting.
    pub required: bool,
    /// Whether the value must never be echoed, logged or stored.
    ///
    /// **Not every credential part is a secret.** A project id or a path to a
    /// credentials file is one a person should be able to see and check, and
    /// redacting it makes a wrong value impossible to spot. A key is not.
    pub secret: bool,
}

impl AuthVar {
    /// A secret held under the grant itself. The common case.
    #[must_use]
    pub const fn secret(name: &'static str) -> Self {
        Self {
            name,
            key: "",
            required: true,
            secret: true,
        }
    }

    /// A value a person may see, held under `<grant>.<key>`.
    #[must_use]
    pub const fn public(name: &'static str, key: &'static str) -> Self {
        Self {
            name,
            key,
            required: true,
            secret: false,
        }
    }

    /// The same, but the provider works without it.
    #[must_use]
    pub const fn optional(mut self) -> Self {
        self.required = false;
        self
    }

    /// Where this part is stored, given the grant the provider chose.
    ///
    /// The whole reason `key` exists: one grant, several named parts, and no
    /// provider inventing its own naming scheme for the second one.
    #[must_use]
    pub fn grant_name(&self, grant: &str) -> String {
        match self.key.is_empty() {
            true => grant.to_owned(),
            false => format!("{grant}.{}", self.key),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::AuthVar;

    // The fixtures below name no vendor **in code**, only in comments. The
    // `no_vendor_names` sweep strips comments and greps what is left, and a
    // type whose whole purpose is to stop core naming vendors would be a poor
    // place to start.

    #[test]
    fn a_plain_secret_is_stored_under_the_grant_itself() {
        let var = AuthVar::secret("ACME_API_KEY");
        assert_eq!(var.grant_name("acme"), "acme");
        assert!(var.secret);
        assert!(var.required);
    }

    /// A provider needing several values holds them under one grant, rather
    /// than inventing a second one nobody granted.
    #[test]
    fn a_keyed_part_hangs_off_the_grant() {
        let project = AuthVar::public("ACME_CLOUD_PROJECT", "project");
        assert_eq!(project.grant_name("acme-cloud"), "acme-cloud.project");
        // A project id is checkable by eye, and redacting it would make a
        // wrong one impossible to spot.
        assert!(!project.secret);
    }

    #[test]
    fn optional_is_declarable_in_a_const() {
        const VARS: &[AuthVar] = &[
            AuthVar::secret("ACME_API_KEY"),
            AuthVar::secret("ACME_LEGACY_KEY").optional(),
        ];
        assert!(VARS[0].required);
        assert!(!VARS[1].required);
    }
}
